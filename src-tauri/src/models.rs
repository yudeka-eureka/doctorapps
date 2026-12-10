use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    #[default]
    Antigravity,
    Claude,
    Codex,
    Gemini,
}

impl ProviderId {
    pub const ALL: [ProviderId; 4] = [
        ProviderId::Antigravity,
        ProviderId::Claude,
        ProviderId::Codex,
        ProviderId::Gemini,
    ];

    pub fn all() -> &'static [ProviderId] {
        &Self::ALL
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderId::Antigravity => "antigravity",
            ProviderId::Claude => "claude",
            ProviderId::Codex => "codex",
            ProviderId::Gemini => "gemini",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ProviderId::Antigravity => "Antigravity",
            ProviderId::Claude => "Claude Code",
            ProviderId::Codex => "Codex",
            ProviderId::Gemini => "Gemini CLI",
        }
    }

    pub fn binary_name(&self) -> &'static str {
        match self {
            ProviderId::Antigravity => "agy",
            ProviderId::Claude => "claude",
            ProviderId::Codex => "codex",
            ProviderId::Gemini => "gemini",
        }
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProviderId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "antigravity" | "agy" => Ok(ProviderId::Antigravity),
            "claude" | "claude-code" | "claudecode" => Ok(ProviderId::Claude),
            "codex" => Ok(ProviderId::Codex),
            "gemini" | "gemini-cli" | "geminicli" => Ok(ProviderId::Gemini),
            other => Err(format!("Unsupported provider id: '{other}'")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: ProviderId,
    pub name: String,
    pub binary: String,
    pub installed: bool,
    pub authenticated: bool,
    pub reachable: bool,
    pub version: Option<String>,
    pub status_message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub terms_accepted: bool,
    pub terms_accepted_at: Option<String>,
    pub selected_provider: ProviderId,
    pub pii_scrubbing_enabled: bool,
    /// Model chosen per provider (key: provider slug). A missing entry means the CLI's own default.
    #[serde(default)]
    pub selected_models: BTreeMap<String, String>,
}

/// One entry of the model picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    /// Value passed to the CLI's `--model` flag.
    pub id: String,
    pub label: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            terms_accepted: false,
            terms_accepted_at: None,
            selected_provider: ProviderId::Antigravity,
            pii_scrubbing_enabled: true,
            selected_models: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionItem {
    pub category: String,
    pub original: String,
    pub placeholder: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrubResult {
    pub scrubbed_text: String,
    pub items: Vec<RedactionItem>,
    pub has_pii: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentAttachment {
    pub id: String,
    pub conversation_id: Option<String>,
    pub filename: String,
    pub file_type: String,
    pub raw_text: String,
    pub scrubbed_text: String,
    pub redactions: Vec<RedactionItem>,
    pub char_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub provider: Option<String>,
    /// Model identifier reported by the provider CLI for this reply, when it reports one.
    #[serde(default)]
    pub model: Option<String>,
    pub attachment_ids: Vec<String>,
    pub disclaimer_appended: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub updated_at: String,
    pub message_count: usize,
    pub last_provider: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDetail {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<ChatMessage>,
    pub documents: Vec<DocumentAttachment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamChunkEvent {
    pub conversation_id: String,
    pub message_id: String,
    pub delta: String,
    pub done: bool,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_id_serde_and_helpers() {
        for (provider, slug, bin, display) in [
            (ProviderId::Antigravity, "antigravity", "agy", "Antigravity"),
            (ProviderId::Claude, "claude", "claude", "Claude Code"),
            (ProviderId::Codex, "codex", "codex", "Codex"),
            (ProviderId::Gemini, "gemini", "gemini", "Gemini CLI"),
        ] {
            assert_eq!(provider.as_str(), slug);
            assert_eq!(provider.binary_name(), bin);
            assert_eq!(provider.display_name(), display);

            let json = serde_json::to_string(&provider).expect("serialize provider");
            assert_eq!(json, format!("\"{slug}\""));

            let parsed: ProviderId = serde_json::from_str(&json).expect("deserialize provider");
            assert_eq!(parsed, provider);
            assert_eq!(ProviderId::from_str(slug).unwrap(), provider);
            assert_eq!(ProviderId::from_str(bin).unwrap(), provider);
        }
        assert!(ProviderId::from_str("unknown-cli").is_err());
    }

    #[test]
    fn app_settings_default_and_camel_case_json() {
        let settings = AppSettings::default();
        assert!(!settings.terms_accepted);
        assert_eq!(settings.terms_accepted_at, None);
        assert_eq!(settings.selected_provider, ProviderId::Antigravity);
        assert!(settings.pii_scrubbing_enabled);

        let val = serde_json::to_value(&settings).expect("to_value");
        assert_eq!(val["termsAccepted"], false);
        assert!(val["termsAcceptedAt"].is_null());
        assert_eq!(val["selectedProvider"], "antigravity");
        assert_eq!(val["piiScrubbingEnabled"], true);
    }
}
