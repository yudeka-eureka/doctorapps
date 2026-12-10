pub mod crypto;
pub mod db;
pub mod ingest;
pub mod models;
pub mod pii;
pub mod prompts;
pub mod providers;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use models::{
    AppSettings, ChatMessage, ConversationDetail, ConversationSummary, DocumentAttachment,
    ProviderId, ProviderStatus, ScrubResult, StreamChunkEvent,
};
use tauri::{Emitter, Manager};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<db::Database>,
}

pub fn resolve_app_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("DOCTORAPPS_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".doctorapps");
        }
    }
    std::env::temp_dir().join("doctorapps-data")
}

impl AppState {
    pub fn init_default() -> Result<Self, String> {
        Self::init_at(&resolve_app_data_dir())
    }

    pub fn init_at(app_data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(app_data_dir)
            .map_err(|e| format!("Failed to create app data directory: {e}"))?;
        let key = crypto::load_or_create_key(app_data_dir)?;
        let db_path = app_data_dir.join("doctorapps.db");
        let database = db::Database::open(&db_path, &key)?;
        Ok(Self {
            db: Arc::new(database),
        })
    }

    pub fn new_in_memory() -> Result<Self, String> {
        let key = [0x42u8; 32];
        let database = db::Database::open_in_memory(&key)?;
        Ok(Self {
            db: Arc::new(database),
        })
    }

    pub fn get_settings_core(&self) -> Result<AppSettings, String> {
        self.db.get_settings()
    }

    pub fn accept_terms_core(&self) -> Result<AppSettings, String> {
        self.db.accept_terms()
    }

    pub fn update_settings_core(&self, settings: AppSettings) -> Result<AppSettings, String> {
        self.db.update_settings(&settings)
    }

    pub async fn check_providers_core(&self) -> Result<Vec<ProviderStatus>, String> {
        tokio::task::spawn_blocking(providers::check_all_providers)
            .await
            .map_err(|e| format!("Provider health check task failed: {e}"))
    }

    pub async fn list_provider_models_core(
        &self,
        provider: ProviderId,
    ) -> Result<Vec<models::ModelOption>, String> {
        tokio::task::spawn_blocking(move || providers::list_models(provider))
            .await
            .map_err(|e| format!("Model listing task failed: {e}"))
    }

    pub fn list_conversations_core(&self) -> Result<Vec<ConversationSummary>, String> {
        self.db.list_conversations()
    }

    pub fn create_conversation_core(
        &self,
        title: Option<String>,
    ) -> Result<ConversationDetail, String> {
        let resolved_title = title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("New Consultation");
        self.db.create_conversation(resolved_title)
    }

    pub fn get_conversation_core(&self, id: &str) -> Result<ConversationDetail, String> {
        self.db.get_conversation(id)
    }

    pub fn delete_conversation_core(&self, id: &str) -> Result<(), String> {
        self.db.delete_conversation(id)
    }

    pub async fn ingest_document_core(
        &self,
        filename: String,
        bytes_base64: String,
        conversation_id: Option<String>,
    ) -> Result<DocumentAttachment, String> {
        let cleaned_b64 = strip_data_url_prefix(bytes_base64.trim());
        let compact_b64: String = cleaned_b64
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();

        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&compact_b64)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&compact_b64))
            .map_err(|e| format!("Invalid base64 document payload: {e}"))?;

        let filename_for_extract = filename.clone();
        let (file_type, raw_text, scrub) = tokio::task::spawn_blocking(move || {
            let detected = ingest::detect_file_type(&filename_for_extract)?;
            let extracted = ingest::extract_text_from_bytes(&filename_for_extract, &bytes)?;
            let scrubbed = pii::scrub_pii(&extracted);
            Ok::<(String, String, ScrubResult), String>((detected, extracted, scrubbed))
        })
        .await
        .map_err(|e| format!("Document ingestion worker failed: {e}"))??;

        let char_count = raw_text.chars().count();
        let normalized_conv_id = conversation_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let doc = DocumentAttachment {
            id: uuid::Uuid::new_v4().to_string(),
            conversation_id: normalized_conv_id,
            filename,
            file_type,
            raw_text,
            scrubbed_text: scrub.scrubbed_text,
            redactions: scrub.items,
            char_count,
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        self.db.save_document(&doc)
    }

    pub fn preview_pii_core(&self, text: &str) -> Result<ScrubResult, String> {
        Ok(pii::scrub_pii(text))
    }

    pub async fn send_health_message_core<F>(
        &self,
        conversation_id: String,
        content: String,
        provider: ProviderId,
        attachment_ids: Vec<String>,
        scrubbed_overrides: Option<HashMap<String, String>>,
        use_scrubbed: bool,
        mut on_event: F,
    ) -> Result<ChatMessage, String>
    where
        F: FnMut(StreamChunkEvent) + Send,
    {
        let settings = self.db.get_settings()?;
        if !settings.terms_accepted {
            return Err(
                "Terms & Conditions must be accepted before starting a health consultation."
                    .to_string(),
            );
        }

        if content.trim().is_empty() && attachment_ids.is_empty() {
            return Err("Please enter a health question or attach a lab document.".to_string());
        }

        let existing_conv = self.db.get_conversation(&conversation_id)?;

        if !attachment_ids.is_empty() {
            self.db
                .link_documents_to_conversation(&attachment_ids, &conversation_id)?;
        }

        let mut attached_docs = Vec::new();
        for doc_id in &attachment_ids {
            let doc = self
                .db
                .get_document(doc_id)?
                .ok_or_else(|| format!("Attached document not found: {doc_id}"))?;
            attached_docs.push(doc);
        }

        // Auto-title untitled / "New Consultation" conversations on first message
        if existing_conv.messages.is_empty() && is_default_conversation_title(&existing_conv.title)
        {
            let auto_title = derive_conversation_title(&content, attached_docs.first());
            let _ = self
                .db
                .update_conversation_title(&conversation_id, &auto_title);
        }

        let effective_content = if content.trim().is_empty() {
            "Please analyze the attached lab/medical document(s) and explain the key findings."
                .to_string()
        } else {
            content
        };

        let user_msg = ChatMessage {
            id: uuid::Uuid::new_v4().to_string(),
            conversation_id: conversation_id.clone(),
            role: "user".to_string(),
            content: effective_content.clone(),
            provider: Some(provider.as_str().to_string()),
            model: None,
            attachment_ids: attachment_ids.clone(),
            disclaimer_appended: false,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.db.append_message(&user_msg)?;

        // Gather document contexts (newly attached documents + any prior documents in this conversation)
        let mut document_contexts = Vec::new();
        let mut seen_doc_ids = std::collections::HashSet::new();

        for doc in attached_docs.iter().chain(existing_conv.documents.iter()) {
            if !seen_doc_ids.insert(doc.id.clone()) {
                continue;
            }
            let doc_body = if let Some(override_text) =
                scrubbed_overrides.as_ref().and_then(|map| map.get(&doc.id))
            {
                override_text.clone()
            } else if use_scrubbed {
                doc.scrubbed_text.clone()
            } else {
                doc.raw_text.clone()
            };

            let display_filename = if use_scrubbed {
                pii::scrub_pii(&doc.filename).scrubbed_text
            } else {
                doc.filename.clone()
            };

            document_contexts.push(format!(
                "Document: {} ({})\n{}",
                display_filename, doc.file_type, doc_body
            ));
        }

        let outbound_query = if use_scrubbed {
            pii::scrub_pii(&effective_content).scrubbed_text
        } else {
            effective_content
        };

        let outbound_history: Vec<ChatMessage> = if use_scrubbed {
            existing_conv
                .messages
                .iter()
                .map(|msg| {
                    let mut cloned = msg.clone();
                    if cloned.role == "user" {
                        cloned.content = pii::scrub_pii(&cloned.content).scrubbed_text;
                    }
                    cloned
                })
                .collect()
        } else {
            existing_conv.messages
        };

        let prompt_mode =
            prompts::select_prompt_mode(&outbound_history, !attachment_ids.is_empty());
        let prompt = prompts::build_health_prompt(
            &outbound_history,
            &outbound_query,
            &document_contexts,
            prompt_mode,
        );

        let assistant_msg_id = uuid::Uuid::new_v4().to_string();
        let stream_conv_id = conversation_id.clone();
        let stream_msg_id = assistant_msg_id.clone();

        let chosen_model = settings.selected_models.get(provider.as_str()).cloned();
        let stream_res =
            providers::stream_chat(provider, chosen_model.as_deref(), &prompt, |chunk| {
                if !chunk.is_empty() {
                    on_event(StreamChunkEvent {
                        conversation_id: stream_conv_id.clone(),
                        message_id: stream_msg_id.clone(),
                        delta: chunk.to_string(),
                        done: false,
                        error: None,
                    });
                }
            })
            .await;

        let chat_output = match stream_res {
            Ok(output) => {
                on_event(StreamChunkEvent {
                    conversation_id: conversation_id.clone(),
                    message_id: assistant_msg_id.clone(),
                    delta: String::new(),
                    done: true,
                    error: None,
                });
                output
            }
            Err(err) => {
                on_event(StreamChunkEvent {
                    conversation_id: conversation_id.clone(),
                    message_id: assistant_msg_id,
                    delta: String::new(),
                    done: true,
                    error: Some(err.clone()),
                });
                return Err(err);
            }
        };

        let assistant_msg = ChatMessage {
            id: assistant_msg_id,
            conversation_id,
            role: "assistant".to_string(),
            content: chat_output.text,
            provider: Some(provider.as_str().to_string()),
            model: chat_output.model,
            attachment_ids: Vec::new(),
            disclaimer_appended: true,
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        self.db.append_message(&assistant_msg)
    }

    pub fn export_doctor_brief_core(
        &self,
        conversation_id: &str,
    ) -> Result<serde_json::Value, String> {
        let conv = self.db.get_conversation(conversation_id)?;
        let brief = prompts::generate_doctor_brief_markdown(&conv);
        Ok(serde_json::json!({
            "markdown": brief,
            "title": conv.title,
        }))
    }
}

fn strip_data_url_prefix(input: &str) -> &str {
    if input.starts_with("data:") {
        if let Some(idx) = input.find(",") {
            return &input[idx + 1..];
        }
    }
    input
}

fn is_default_conversation_title(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("New Consultation")
        || trimmed.eq_ignore_ascii_case("New Chat")
        || trimmed.eq_ignore_ascii_case("Untitled")
}

fn derive_conversation_title(content: &str, first_doc: Option<&DocumentAttachment>) -> String {
    let first_line = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");

    if !first_line.is_empty() {
        let max_chars = 48;
        let char_count = first_line.chars().count();
        if char_count <= max_chars {
            return first_line.to_string();
        }
        let truncated: String = first_line.chars().take(max_chars).collect();
        return format!("{}…", truncated.trim_end());
    }

    if let Some(doc) = first_doc {
        return format!("Lab Analysis: {}", doc.filename);
    }

    "Health Consultation".to_string()
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Result<AppSettings, String> {
    state.get_settings_core()
}

#[tauri::command]
fn accept_terms(state: tauri::State<'_, AppState>) -> Result<AppSettings, String> {
    state.accept_terms_core()
}

#[tauri::command]
fn update_settings(
    settings: AppSettings,
    state: tauri::State<'_, AppState>,
) -> Result<AppSettings, String> {
    state.update_settings_core(settings)
}

#[tauri::command]
async fn check_providers(state: tauri::State<'_, AppState>) -> Result<Vec<ProviderStatus>, String> {
    state.check_providers_core().await
}

#[tauri::command]
fn list_conversations(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ConversationSummary>, String> {
    state.list_conversations_core()
}

#[tauri::command]
fn create_conversation(
    title: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<ConversationDetail, String> {
    state.create_conversation_core(title)
}

#[tauri::command]
fn get_conversation(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<ConversationDetail, String> {
    state.get_conversation_core(&id)
}

#[tauri::command]
fn delete_conversation(id: String, state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.delete_conversation_core(&id)
}

#[tauri::command]
async fn ingest_document(
    filename: String,
    bytes_base64: String,
    conversation_id: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<DocumentAttachment, String> {
    state
        .ingest_document_core(filename, bytes_base64, conversation_id)
        .await
}

#[tauri::command]
fn preview_pii(text: String, state: tauri::State<'_, AppState>) -> Result<ScrubResult, String> {
    state.preview_pii_core(&text)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn send_health_message(
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    conversation_id: String,
    content: String,
    provider: ProviderId,
    attachment_ids: Vec<String>,
    scrubbed_overrides: Option<HashMap<String, String>>,
    use_scrubbed: bool,
) -> Result<ChatMessage, String> {
    state
        .send_health_message_core(
            conversation_id,
            content,
            provider,
            attachment_ids,
            scrubbed_overrides,
            use_scrubbed,
            |event| {
                let _ = app_handle.emit("chat-stream-chunk", event);
            },
        )
        .await
}

#[tauri::command]
async fn list_provider_models(
    provider: ProviderId,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<models::ModelOption>, String> {
    state.list_provider_models_core(provider).await
}

/// Opens the native print dialog for the main window (Save as PDF lives there on macOS).
#[tauri::command]
fn print_window(window: tauri::WebviewWindow) -> Result<(), String> {
    window
        .print()
        .map_err(|e| format!("Failed to open the print dialog: {e}"))
}

#[tauri::command]
fn export_doctor_brief(
    conversation_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    state.export_doctor_brief_core(&conversation_id)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = if std::env::var("DOCTORAPPS_DATA_DIR").is_ok() {
                resolve_app_data_dir()
            } else {
                resolve_app_data_dir()
            };
            let state = AppState::init_at(&data_dir).or_else(|_| {
                let fallback = app
                    .path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir().join("doctorapps-data"));
                AppState::init_at(&fallback)
            })?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            accept_terms,
            update_settings,
            check_providers,
            list_conversations,
            create_conversation,
            get_conversation,
            delete_conversation,
            ingest_document,
            preview_pii,
            send_health_message,
            export_doctor_brief,
            print_window,
            list_provider_models,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KonsultasiDokterAI Tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_data_url_prefix() {
        assert_eq!(
            strip_data_url_prefix("data:application/pdf;base64,JVBERi0xLjQ="),
            "JVBERi0xLjQ="
        );
        assert_eq!(strip_data_url_prefix("JVBERi0xLjQ="), "JVBERi0xLjQ=");
    }

    #[test]
    fn test_derive_conversation_title() {
        assert_eq!(
            derive_conversation_title("Explain my HbA1c of 7.8%", None),
            "Explain my HbA1c of 7.8%"
        );
        let long_prompt = "Can you explain all abnormal biomarkers in my comprehensive metabolic and lipid panel from yesterday?";
        let derived = derive_conversation_title(long_prompt, None);
        assert!(derived.ends_with('…'));
        assert!(derived.chars().count() <= 49);
    }

    #[tokio::test]
    async fn test_app_state_terms_gate_and_consultation_flow() {
        let state = AppState::new_in_memory().expect("in-memory AppState");

        // Initial settings must require terms acceptance
        let initial = state.get_settings_core().expect("get_settings");
        assert!(!initial.terms_accepted);

        let conv = state
            .create_conversation_core(None)
            .expect("create_conversation");
        assert_eq!(conv.title, "New Consultation");

        // Sending before accepting terms must be blocked
        let blocked = state
            .send_health_message_core(
                conv.id.clone(),
                "My HbA1c is 7.8%".to_string(),
                ProviderId::Antigravity,
                vec![],
                None,
                true,
                |_| {},
            )
            .await;
        assert!(blocked.is_err());

        // Accept terms
        let accepted = state.accept_terms_core().expect("accept_terms");
        assert!(accepted.terms_accepted);
        assert!(accepted.terms_accepted_at.is_some());

        // Preview PII works via core
        let scrub = state
            .preview_pii_core("Patient Name: Budi Santoso\nHbA1c: 7.8%")
            .expect("preview_pii");
        assert!(scrub.has_pii);
        assert!(!scrub.scrubbed_text.contains("Budi Santoso"));
    }
}
