use std::fs;
use std::path::Path;
use std::str::FromStr;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::crypto::{decrypt_str, encrypt_str};
use crate::models::{
    AppSettings, ChatMessage, ConversationDetail, ConversationSummary, DocumentAttachment,
    ProviderId, RedactionItem,
};

pub struct Database {
    conn: Mutex<Connection>,
    key: [u8; 32],
}

impl Database {
    /// Opens (or creates) an encrypted-at-rest SQLite database at `db_path`.
    pub fn open(db_path: &Path, key: &[u8; 32]) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "Failed to create database directory '{}': {e}",
                        parent.display()
                    )
                })?;
            }
        }

        let conn = Connection::open(db_path).map_err(|e| {
            format!(
                "Failed to open SQLite database '{}': {e}",
                db_path.display()
            )
        })?;

        #[cfg(unix)]
        if db_path.exists() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(db_path, fs::Permissions::from_mode(0o600));
        }

        let db = Self {
            conn: Mutex::new(conn),
            key: *key,
        };
        db.init_schema(true)?;
        Ok(db)
    }

    /// Opens an in-memory SQLite database using `key` for field-level AES-256-GCM encryption.
    pub fn open_in_memory(key: &[u8; 32]) -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed to open in-memory SQLite database: {e}"))?;

        let db = Self {
            conn: Mutex::new(conn),
            key: *key,
        };
        db.init_schema(false)?;
        Ok(db)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "Database connection mutex poisoned".to_string())
    }

    fn init_schema(&self, enable_wal: bool) -> Result<(), String> {
        let conn = self.lock_conn()?;

        if enable_wal {
            conn.execute_batch("PRAGMA journal_mode = WAL;")
                .map_err(|e| format!("Failed to enable SQLite WAL mode: {e}"))?;
        }

        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                terms_accepted INTEGER NOT NULL DEFAULT 0,
                terms_accepted_at TEXT,
                selected_provider TEXT NOT NULL DEFAULT 'antigravity',
                pii_scrubbing_enabled INTEGER NOT NULL DEFAULT 1
            );

            INSERT OR IGNORE INTO settings (
                id,
                terms_accepted,
                terms_accepted_at,
                selected_provider,
                pii_scrubbing_enabled
            ) VALUES (1, 0, NULL, 'antigravity', 1);

            CREATE TABLE IF NOT EXISTS conversations (
                id TEXT PRIMARY KEY,
                title_enc TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS documents (
                id TEXT PRIMARY KEY,
                conversation_id TEXT REFERENCES conversations(id) ON DELETE CASCADE,
                filename_enc TEXT NOT NULL,
                file_type TEXT NOT NULL,
                raw_text_enc TEXT NOT NULL,
                scrubbed_text_enc TEXT NOT NULL,
                redactions_enc TEXT NOT NULL,
                char_count INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_documents_conversation_id
                ON documents(conversation_id);

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                role TEXT NOT NULL,
                content_enc TEXT NOT NULL,
                provider TEXT,
                attachment_ids_json TEXT NOT NULL,
                disclaimer_appended INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_messages_conversation_id
                ON messages(conversation_id);
            ",
        )
        .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

        // Databases created before the model column existed get it added here.
        let has_model_column = conn.prepare("SELECT model FROM messages LIMIT 0").is_ok();
        if !has_model_column {
            conn.execute("ALTER TABLE messages ADD COLUMN model TEXT", [])
                .map_err(|e| format!("Failed to add messages.model column: {e}"))?;
        }

        let has_models_column = conn
            .prepare("SELECT selected_models_json FROM settings LIMIT 0")
            .is_ok();
        if !has_models_column {
            conn.execute(
                "ALTER TABLE settings ADD COLUMN selected_models_json TEXT NOT NULL DEFAULT '{}'",
                [],
            )
            .map_err(|e| format!("Failed to add settings.selected_models_json column: {e}"))?;
        }

        Ok(())
    }

    pub fn get_settings(&self) -> Result<AppSettings, String> {
        let conn = self.lock_conn()?;
        Self::read_settings_from_conn(&conn)
    }

    fn read_settings_from_conn(conn: &Connection) -> Result<AppSettings, String> {
        let row = conn
            .query_row(
                "SELECT terms_accepted, terms_accepted_at, selected_provider, pii_scrubbing_enabled, selected_models_json
                 FROM settings WHERE id = 1",
                [],
                |row| {
                    let terms_accepted: i64 = row.get(0)?;
                    let terms_accepted_at: Option<String> = row.get(1)?;
                    let provider_str: String = row.get(2)?;
                    let pii_enabled: i64 = row.get(3)?;
                    let models_json: String = row.get(4)?;
                    Ok((terms_accepted, terms_accepted_at, provider_str, pii_enabled, models_json))
                },
            )
            .optional()
            .map_err(|e| format!("Failed to query settings: {e}"))?;

        match row {
            Some((terms_accepted, terms_accepted_at, provider_str, pii_enabled, models_json)) => {
                let selected_provider =
                    ProviderId::from_str(&provider_str).unwrap_or(ProviderId::Antigravity);
                Ok(AppSettings {
                    terms_accepted: terms_accepted != 0,
                    terms_accepted_at,
                    selected_provider,
                    pii_scrubbing_enabled: pii_enabled != 0,
                    selected_models: serde_json::from_str(&models_json).unwrap_or_default(),
                })
            }
            None => Ok(AppSettings::default()),
        }
    }

    pub fn update_settings(&self, settings: &AppSettings) -> Result<AppSettings, String> {
        let conn = self.lock_conn()?;
        let effective_accepted_at = if settings.terms_accepted {
            Some(
                settings
                    .terms_accepted_at
                    .clone()
                    .unwrap_or_else(|| Utc::now().to_rfc3339()),
            )
        } else {
            None
        };

        let clean_models: std::collections::BTreeMap<String, String> = settings
            .selected_models
            .iter()
            .filter(|(provider, model)| {
                ProviderId::from_str(provider).is_ok() && crate::providers::is_valid_model_id(model)
            })
            .map(|(k, v)| (k.clone(), v.trim().to_string()))
            .collect();
        let models_json = serde_json::to_string(&clean_models)
            .map_err(|e| format!("Failed to serialize selected models: {e}"))?;

        conn.execute(
            "INSERT INTO settings (id, terms_accepted, terms_accepted_at, selected_provider, pii_scrubbing_enabled, selected_models_json)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                terms_accepted = excluded.terms_accepted,
                terms_accepted_at = excluded.terms_accepted_at,
                selected_provider = excluded.selected_provider,
                pii_scrubbing_enabled = excluded.pii_scrubbing_enabled,
                selected_models_json = excluded.selected_models_json",
            params![
                i64::from(settings.terms_accepted),
                effective_accepted_at,
                settings.selected_provider.as_str(),
                i64::from(settings.pii_scrubbing_enabled),
                models_json,
            ],
        )
        .map_err(|e| format!("Failed to update settings: {e}"))?;

        Self::read_settings_from_conn(&conn)
    }

    pub fn accept_terms(&self) -> Result<AppSettings, String> {
        let conn = self.lock_conn()?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "UPDATE settings
             SET terms_accepted = 1,
                 terms_accepted_at = COALESCE(terms_accepted_at, ?1)
             WHERE id = 1",
            params![now],
        )
        .map_err(|e| format!("Failed to persist terms acceptance: {e}"))?;

        Self::read_settings_from_conn(&conn)
    }

    pub fn list_conversations(&self) -> Result<Vec<ConversationSummary>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT
                    c.id,
                    c.title_enc,
                    c.updated_at,
                    (SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id) AS message_count,
                    (SELECT m2.provider
                     FROM messages m2
                     WHERE m2.conversation_id = c.id AND m2.provider IS NOT NULL
                     ORDER BY m2.created_at DESC, m2.rowid DESC
                     LIMIT 1) AS last_provider
                 FROM conversations c
                 ORDER BY c.updated_at DESC, c.rowid DESC",
            )
            .map_err(|e| format!("Failed to prepare list_conversations query: {e}"))?;

        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(|e| format!("Failed to execute list_conversations query: {e}"))?;

        let mut summaries = Vec::new();
        for row in rows {
            let (id, title_enc, updated_at, msg_count, last_provider) =
                row.map_err(|e| format!("Failed to read conversation row: {e}"))?;
            let title = decrypt_str(&self.key, &title_enc)?;
            summaries.push(ConversationSummary {
                id,
                title,
                updated_at,
                message_count: msg_count.max(0) as usize,
                last_provider,
            });
        }

        Ok(summaries)
    }

    pub fn create_conversation(&self, title: &str) -> Result<ConversationDetail, String> {
        let conn = self.lock_conn()?;
        let id = Uuid::new_v4().to_string();
        let clean_title = {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                "New Consultation"
            } else {
                trimmed
            }
        };
        let title_enc = encrypt_str(&self.key, clean_title)?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "INSERT INTO conversations (id, title_enc, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, title_enc, now, now],
        )
        .map_err(|e| format!("Failed to insert conversation: {e}"))?;

        Ok(ConversationDetail {
            id,
            title: clean_title.to_string(),
            created_at: now.clone(),
            updated_at: now,
            messages: Vec::new(),
            documents: Vec::new(),
        })
    }

    pub fn get_conversation(&self, id: &str) -> Result<ConversationDetail, String> {
        let conn = self.lock_conn()?;

        let conv_row = conn
            .query_row(
                "SELECT id, title_enc, created_at, updated_at
                 FROM conversations
                 WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("Failed to query conversation '{id}': {e}"))?
            .ok_or_else(|| format!("Conversation not found: {id}"))?;

        let (conv_id, title_enc, created_at, updated_at) = conv_row;
        let title = decrypt_str(&self.key, &title_enc)?;

        // Load messages in chronological order.
        let mut msg_stmt = conn
            .prepare(
                "SELECT id, conversation_id, role, content_enc, provider, attachment_ids_json, disclaimer_appended, created_at, model
                 FROM messages
                 WHERE conversation_id = ?1
                 ORDER BY created_at ASC, rowid ASC",
            )
            .map_err(|e| format!("Failed to prepare messages query: {e}"))?;

        let msg_rows = msg_stmt
            .query_map(params![id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                ))
            })
            .map_err(|e| format!("Failed to query messages: {e}"))?;

        let mut messages = Vec::new();
        for row in msg_rows {
            let (
                msg_id,
                conversation_id,
                role,
                content_enc,
                provider,
                attachment_ids_json,
                disclaimer_appended,
                msg_created_at,
                model,
            ) = row.map_err(|e| format!("Failed to read message row: {e}"))?;

            let content = decrypt_str(&self.key, &content_enc)?;
            let attachment_ids: Vec<String> = serde_json::from_str(&attachment_ids_json)
                .map_err(|e| format!("Failed to parse message attachment_ids JSON: {e}"))?;

            messages.push(ChatMessage {
                id: msg_id,
                conversation_id,
                role,
                content,
                provider,
                model,
                attachment_ids,
                disclaimer_appended: disclaimer_appended != 0,
                created_at: msg_created_at,
            });
        }

        // Load linked documents in chronological order.
        let mut doc_stmt = conn
            .prepare(
                "SELECT id, conversation_id, filename_enc, file_type, raw_text_enc, scrubbed_text_enc, redactions_enc, char_count, created_at
                 FROM documents
                 WHERE conversation_id = ?1
                 ORDER BY created_at ASC, rowid ASC",
            )
            .map_err(|e| format!("Failed to prepare documents query: {e}"))?;

        let doc_rows = doc_stmt
            .query_map(params![id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, String>(8)?,
                ))
            })
            .map_err(|e| format!("Failed to query documents: {e}"))?;

        let mut documents = Vec::new();
        for row in doc_rows {
            let raw_tuple = row.map_err(|e| format!("Failed to read document row: {e}"))?;
            documents.push(self.decrypt_document_row(raw_tuple)?);
        }

        Ok(ConversationDetail {
            id: conv_id,
            title,
            created_at,
            updated_at,
            messages,
            documents,
        })
    }

    pub fn update_conversation_title(&self, id: &str, title: &str) -> Result<(), String> {
        let conn = self.lock_conn()?;
        let clean_title = {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                "New Consultation"
            } else {
                trimmed
            }
        };
        let title_enc = encrypt_str(&self.key, clean_title)?;
        let now = Utc::now().to_rfc3339();

        let affected = conn
            .execute(
                "UPDATE conversations
                 SET title_enc = ?1, updated_at = ?2
                 WHERE id = ?3",
                params![title_enc, now, id],
            )
            .map_err(|e| format!("Failed to update conversation title: {e}"))?;

        if affected == 0 {
            return Err(format!("Conversation not found: {id}"));
        }
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> Result<(), String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Failed to begin delete transaction: {e}"))?;

        tx.execute(
            "DELETE FROM messages WHERE conversation_id = ?1",
            params![id],
        )
        .map_err(|e| format!("Failed to delete conversation messages: {e}"))?;
        tx.execute(
            "DELETE FROM documents WHERE conversation_id = ?1",
            params![id],
        )
        .map_err(|e| format!("Failed to delete conversation documents: {e}"))?;
        tx.execute("DELETE FROM conversations WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete conversation: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit conversation deletion: {e}"))?;
        Ok(())
    }

    pub fn save_document(&self, doc: &DocumentAttachment) -> Result<DocumentAttachment, String> {
        let conn = self.lock_conn()?;

        let id = if doc.id.trim().is_empty() {
            Uuid::new_v4().to_string()
        } else {
            doc.id.clone()
        };

        let normalized_conv_id = doc
            .conversation_id
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let created_at = if doc.created_at.trim().is_empty() {
            Utc::now().to_rfc3339()
        } else {
            doc.created_at.clone()
        };

        let filename_enc = encrypt_str(&self.key, &doc.filename)?;
        let raw_text_enc = encrypt_str(&self.key, &doc.raw_text)?;
        let scrubbed_text_enc = encrypt_str(&self.key, &doc.scrubbed_text)?;
        let redactions_json = serde_json::to_string(&doc.redactions)
            .map_err(|e| format!("Failed to serialize document redactions: {e}"))?;
        let redactions_enc = encrypt_str(&self.key, &redactions_json)?;

        conn.execute(
            "INSERT INTO documents (
                id,
                conversation_id,
                filename_enc,
                file_type,
                raw_text_enc,
                scrubbed_text_enc,
                redactions_enc,
                char_count,
                created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(id) DO UPDATE SET
                conversation_id = excluded.conversation_id,
                filename_enc = excluded.filename_enc,
                file_type = excluded.file_type,
                raw_text_enc = excluded.raw_text_enc,
                scrubbed_text_enc = excluded.scrubbed_text_enc,
                redactions_enc = excluded.redactions_enc,
                char_count = excluded.char_count,
                created_at = excluded.created_at",
            params![
                id,
                normalized_conv_id,
                filename_enc,
                doc.file_type,
                raw_text_enc,
                scrubbed_text_enc,
                redactions_enc,
                doc.char_count as i64,
                created_at,
            ],
        )
        .map_err(|e| format!("Failed to save encrypted document: {e}"))?;

        if let Some(ref cid) = normalized_conv_id {
            let now = Utc::now().to_rfc3339();
            let _ = conn.execute(
                "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
                params![now, cid],
            );
        }

        Ok(DocumentAttachment {
            id,
            conversation_id: normalized_conv_id,
            filename: doc.filename.clone(),
            file_type: doc.file_type.clone(),
            raw_text: doc.raw_text.clone(),
            scrubbed_text: doc.scrubbed_text.clone(),
            redactions: doc.redactions.clone(),
            char_count: doc.char_count,
            created_at,
        })
    }

    pub fn link_documents_to_conversation(
        &self,
        doc_ids: &[String],
        conversation_id: &str,
    ) -> Result<(), String> {
        if doc_ids.is_empty() {
            return Ok(());
        }

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Failed to start link_documents transaction: {e}"))?;

        for doc_id in doc_ids {
            tx.execute(
                "UPDATE documents SET conversation_id = ?1 WHERE id = ?2",
                params![conversation_id, doc_id],
            )
            .map_err(|e| {
                format!("Failed to link document '{doc_id}' to '{conversation_id}': {e}")
            })?;
        }

        let now = Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![now, conversation_id],
        )
        .map_err(|e| format!("Failed to touch conversation updated_at: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit link_documents transaction: {e}"))?;
        Ok(())
    }

    pub fn get_document(&self, id: &str) -> Result<Option<DocumentAttachment>, String> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT id, conversation_id, filename_enc, file_type, raw_text_enc, scrubbed_text_enc, redactions_enc, char_count, created_at
                 FROM documents
                 WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, String>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("Failed to query document '{id}': {e}"))?;

        match row {
            Some(raw_tuple) => Ok(Some(self.decrypt_document_row(raw_tuple)?)),
            None => Ok(None),
        }
    }

    #[allow(clippy::type_complexity)]
    fn decrypt_document_row(
        &self,
        row: (
            String,
            Option<String>,
            String,
            String,
            String,
            String,
            String,
            i64,
            String,
        ),
    ) -> Result<DocumentAttachment, String> {
        let (
            id,
            conversation_id,
            filename_enc,
            file_type,
            raw_text_enc,
            scrubbed_text_enc,
            redactions_enc,
            char_count,
            created_at,
        ) = row;

        let filename = decrypt_str(&self.key, &filename_enc)?;
        let raw_text = decrypt_str(&self.key, &raw_text_enc)?;
        let scrubbed_text = decrypt_str(&self.key, &scrubbed_text_enc)?;
        let redactions_json = decrypt_str(&self.key, &redactions_enc)?;
        let redactions: Vec<RedactionItem> = serde_json::from_str(&redactions_json)
            .map_err(|e| format!("Failed to deserialize decrypted redactions JSON: {e}"))?;

        Ok(DocumentAttachment {
            id,
            conversation_id,
            filename,
            file_type,
            raw_text,
            scrubbed_text,
            redactions,
            char_count: char_count.max(0) as usize,
            created_at,
        })
    }

    pub fn append_message(&self, msg: &ChatMessage) -> Result<ChatMessage, String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Failed to start append_message transaction: {e}"))?;

        let id = if msg.id.trim().is_empty() {
            Uuid::new_v4().to_string()
        } else {
            msg.id.clone()
        };

        let created_at = if msg.created_at.trim().is_empty() {
            Utc::now().to_rfc3339()
        } else {
            msg.created_at.clone()
        };

        let content_enc = encrypt_str(&self.key, &msg.content)?;
        let attachment_ids_json = serde_json::to_string(&msg.attachment_ids)
            .map_err(|e| format!("Failed to serialize attachment_ids: {e}"))?;

        tx.execute(
            "INSERT INTO messages (
                id,
                conversation_id,
                role,
                content_enc,
                provider,
                attachment_ids_json,
                disclaimer_appended,
                created_at,
                model
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                msg.conversation_id,
                msg.role,
                content_enc,
                msg.provider,
                attachment_ids_json,
                i64::from(msg.disclaimer_appended),
                created_at,
                msg.model,
            ],
        )
        .map_err(|e| format!("Failed to insert encrypted message: {e}"))?;

        let updated_at = Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![updated_at, msg.conversation_id],
        )
        .map_err(|e| format!("Failed to update conversation timestamp: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit append_message transaction: {e}"))?;

        Ok(ChatMessage {
            id,
            conversation_id: msg.conversation_id.clone(),
            role: msg.role.clone(),
            content: msg.content.clone(),
            provider: msg.provider.clone(),
            model: msg.model.clone(),
            attachment_ids: msg.attachment_ids.clone(),
            disclaimer_appended: msg.disclaimer_appended,
            created_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive_sha256_key;

    fn test_key() -> [u8; 32] {
        derive_sha256_key(b"db-unit-test-secret", b"doctorapps-db")
    }

    #[test]
    fn settings_lifecycle_defaults_accept_terms_and_update() {
        let db = Database::open_in_memory(&test_key()).expect("open in memory");

        let initial = db.get_settings().expect("get initial settings");
        assert!(!initial.terms_accepted);
        assert!(initial.terms_accepted_at.is_none());
        assert_eq!(initial.selected_provider, ProviderId::Antigravity);
        assert!(initial.pii_scrubbing_enabled);

        let accepted = db.accept_terms().expect("accept terms");
        assert!(accepted.terms_accepted);
        assert!(accepted.terms_accepted_at.is_some());

        let updated = db
            .update_settings(&AppSettings {
                terms_accepted: true,
                terms_accepted_at: accepted.terms_accepted_at.clone(),
                selected_provider: ProviderId::Claude,
                selected_models: Default::default(),
                pii_scrubbing_enabled: false,
            })
            .expect("update settings");

        assert!(updated.terms_accepted);
        assert_eq!(updated.selected_provider, ProviderId::Claude);
        assert!(!updated.pii_scrubbing_enabled);
    }

    #[test]
    fn conversations_documents_and_messages_crud_roundtrip() {
        let db = Database::open_in_memory(&test_key()).expect("open in memory");

        // Upload a document before linking to any conversation.
        let pending_doc = DocumentAttachment {
            id: Uuid::new_v4().to_string(),
            conversation_id: None,
            filename: "budi_lipid_panel_2026.pdf".to_string(),
            file_type: "pdf".to_string(),
            raw_text: "Patient Name: Budi Santoso\nLDL Cholesterol: 168 mg/dL".to_string(),
            scrubbed_text: "Patient Name: [PATIENT_NAME]\nLDL Cholesterol: 168 mg/dL".to_string(),
            redactions: vec![RedactionItem {
                category: "Patient Name".to_string(),
                original: "Budi Santoso".to_string(),
                placeholder: "[PATIENT_NAME]".to_string(),
                count: 1,
            }],
            char_count: 53,
            created_at: Utc::now().to_rfc3339(),
        };

        let saved_doc = db.save_document(&pending_doc).expect("save pending doc");
        assert_eq!(saved_doc.conversation_id, None);
        assert_eq!(
            db.get_document(&saved_doc.id)
                .expect("get doc")
                .expect("doc exists"),
            saved_doc
        );

        let conv = db
            .create_conversation("Lipid & HbA1c Follow-Up")
            .expect("create conversation");
        assert_eq!(conv.title, "Lipid & HbA1c Follow-Up");

        db.link_documents_to_conversation(std::slice::from_ref(&saved_doc.id), &conv.id)
            .expect("link document");

        let user_msg = db
            .append_message(&ChatMessage {
                id: Uuid::new_v4().to_string(),
                conversation_id: conv.id.clone(),
                role: "user".to_string(),
                content: "My LDL is 168 mg/dL and HbA1c is 7.8%. What should I ask my doctor?"
                    .to_string(),
                provider: Some("claude".to_string()),
                model: None,
                attachment_ids: vec![saved_doc.id.clone()],
                disclaimer_appended: false,
                created_at: "2026-03-10T10:00:00Z".to_string(),
            })
            .expect("append user msg");

        let assistant_msg = db
            .append_message(&ChatMessage {
                id: Uuid::new_v4().to_string(),
                conversation_id: conv.id.clone(),
                role: "assistant".to_string(),
                content: "## 1. Key Findings\n**LDL 168 mg/dL (HIGH)**".to_string(),
                provider: Some("claude".to_string()),
                model: None,
                attachment_ids: vec![],
                disclaimer_appended: true,
                created_at: "2026-03-10T10:00:05Z".to_string(),
            })
            .expect("append assistant msg");

        db.update_conversation_title(&conv.id, "Budi Lipid & HbA1c Consultation")
            .expect("update title");

        let summaries = db.list_conversations().expect("list conversations");
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].title, "Budi Lipid & HbA1c Consultation");
        assert_eq!(summaries[0].message_count, 2);
        assert_eq!(summaries[0].last_provider.as_deref(), Some("claude"));

        let detail = db.get_conversation(&conv.id).expect("get conversation");
        assert_eq!(detail.messages.len(), 2);
        assert_eq!(detail.messages[0], user_msg);
        assert_eq!(detail.messages[1], assistant_msg);
        assert_eq!(detail.documents.len(), 1);
        assert_eq!(detail.documents[0].filename, "budi_lipid_panel_2026.pdf");
        assert_eq!(detail.documents[0].redactions[0].original, "Budi Santoso");

        // Deleting conversation removes conversation, messages, and linked documents.
        db.delete_conversation(&conv.id)
            .expect("delete conversation");
        assert!(db.get_conversation(&conv.id).is_err());
        assert_eq!(
            db.get_document(&saved_doc.id).expect("get deleted doc"),
            None
        );
        assert!(db
            .list_conversations()
            .expect("list after delete")
            .is_empty());
    }

    #[test]
    fn raw_sqlite_tables_and_disk_file_never_expose_plaintext_health_data() {
        let temp_dir = std::env::temp_dir().join(format!("doctorapps-db-enc-{}", Uuid::new_v4()));
        let db_path = temp_dir.join("vault.sqlite3");
        let key = test_key();
        let db = Database::open(&db_path, &key).expect("open disk sqlite");

        let conv = db
            .create_conversation("Secret Oncology & HbA1c Review for Siti Rahmawati")
            .expect("create conv");

        let doc = db
            .save_document(&DocumentAttachment {
                id: Uuid::new_v4().to_string(),
                conversation_id: Some(conv.id.clone()),
                filename: "siti_rahmawati_private_lab.pdf".to_string(),
                file_type: "pdf".to_string(),
                raw_text:
                    "Nama Pasien: Siti Rahmawati | NIK: 3174055209900008 | Potassium: 6.4 mmol/L"
                        .to_string(),
                scrubbed_text:
                    "Nama Pasien: [PATIENT_NAME] | NIK: [NATIONAL_ID] | Potassium: 6.4 mmol/L"
                        .to_string(),
                redactions: vec![
                    RedactionItem {
                        category: "Patient Name".to_string(),
                        original: "Siti Rahmawati".to_string(),
                        placeholder: "[PATIENT_NAME]".to_string(),
                        count: 1,
                    },
                    RedactionItem {
                        category: "National ID".to_string(),
                        original: "3174055209900008".to_string(),
                        placeholder: "[NATIONAL_ID]".to_string(),
                        count: 1,
                    },
                ],
                char_count: 75,
                created_at: Utc::now().to_rfc3339(),
            })
            .expect("save encrypted doc");

        db.append_message(&ChatMessage {
            id: Uuid::new_v4().to_string(),
            conversation_id: conv.id.clone(),
            role: "user".to_string(),
            content: "Siti Rahmawati has Potassium 6.4 mmol/L and dizziness".to_string(),
            provider: Some("gemini".to_string()),
            model: None,
            attachment_ids: vec![doc.id.clone()],
            disclaimer_appended: false,
            created_at: Utc::now().to_rfc3339(),
        })
        .expect("append encrypted message");

        let sensitive_markers = [
            "Siti Rahmawati",
            "Oncology",
            "siti_rahmawati_private_lab.pdf",
            "3174055209900008",
            "Potassium: 6.4 mmol/L",
            "Potassium 6.4 mmol/L",
            "dizziness",
        ];

        // 1. Directly inspect raw SQLite table columns via SQL query.
        {
            let conn = db.lock_conn().expect("lock raw conn");
            let raw_title: String = conn
                .query_row(
                    "SELECT title_enc FROM conversations WHERE id = ?1",
                    params![conv.id],
                    |r| r.get(0),
                )
                .expect("raw title_enc");

            let raw_msg: String = conn
                .query_row(
                    "SELECT content_enc FROM messages WHERE conversation_id = ?1",
                    params![conv.id],
                    |r| r.get(0),
                )
                .expect("raw content_enc");

            let (raw_filename, raw_body, raw_scrubbed, raw_redactions): (
                String,
                String,
                String,
                String,
            ) = conn
                .query_row(
                    "SELECT filename_enc, raw_text_enc, scrubbed_text_enc, redactions_enc
                     FROM documents WHERE id = ?1",
                    params![doc.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .expect("raw document columns");

            for ciphertext_col in [
                &raw_title,
                &raw_msg,
                &raw_filename,
                &raw_body,
                &raw_scrubbed,
                &raw_redactions,
            ] {
                assert!(
                    !ciphertext_col.is_empty(),
                    "encrypted column must contain non-empty base64 ciphertext"
                );
                for marker in sensitive_markers {
                    assert!(
                        !ciphertext_col.contains(marker),
                        "Plaintext leak '{marker}' found in raw SQLite column '{ciphertext_col}'!"
                    );
                }
            }

            // Force WAL checkpoint so all pages flush to the main database file on disk.
            conn.execute_batch("PRAGMA wal_checkpoint(FULL);")
                .expect("wal checkpoint");
        }

        // 2. Inspect raw bytes of the SQLite database file on disk.
        let disk_bytes = fs::read(&db_path).expect("read sqlite file bytes");
        let lossy_disk_str = String::from_utf8_lossy(&disk_bytes);
        for marker in sensitive_markers {
            assert!(
                !lossy_disk_str.contains(marker),
                "Plaintext leak '{marker}' found in raw on-disk SQLite database bytes!"
            );
        }

        drop(db);
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
