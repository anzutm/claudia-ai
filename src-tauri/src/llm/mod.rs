pub mod gemini;
pub mod persona;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emotion {
    Neutral,
    Happy,
    Thinking,
    Smug,
    Worried,
    Annoyed,
}

impl Emotion {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Happy => "happy",
            Self::Thinking => "thinking",
            Self::Smug => "smug",
            Self::Worried => "worried",
            Self::Annoyed => "annoyed",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "happy" => Self::Happy,
            "thinking" => Self::Thinking,
            "smug" => Self::Smug,
            "worried" => Self::Worried,
            "annoyed" => Self::Annoyed,
            _ => Self::Neutral,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct LlmImageAttachment {
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone)]
pub struct LlmMessage {
    pub role: MessageRole,
    pub content: String,
    pub reply_to_snippet: Option<String>,
    pub extra_context: Option<String>,
    pub image: Option<LlmImageAttachment>,
}

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub system_prompt: String,
    pub messages: Vec<LlmMessage>,
    pub temperature: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolRequest {
    pub action: String,
    pub target: Option<String>,
    pub value: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClaudiaReply {
    pub emotion: Emotion,
    pub bubbles: Vec<String>,
    pub tool_request: Option<ToolRequest>,
}

#[derive(Debug)]
pub enum LlmError {
    MissingApiKey,
    InvalidApiKey,
    RateLimited,
    ServiceUnavailable,
    Timeout,
    Network(String),
    ProviderError(String),
}

impl LlmError {
    pub fn to_user_message(&self) -> String {
        match self {
            Self::MissingApiKey => {
                "Gemini API key belum diatur. Buka ikon kunci di header untuk menempelkan API key."
                    .to_string()
            }
            Self::InvalidApiKey => {
                "Gemini API key ditolak atau tidak valid. Periksa kembali API key di pengaturan."
                    .to_string()
            }
            Self::RateLimited => {
                "Gemini Free Tier sedang mencapai batas permintaan (429). Tunggu sebentar lalu coba lagi."
                    .to_string()
            }
            Self::ServiceUnavailable => {
                "Server Gemini sedang sibuk sementara (503). Silakan coba lagi beberapa saat lagi."
                    .to_string()
            }
            Self::Timeout => {
                "Permintaan ke Gemini melebihi batas waktu 60 detik. Periksa koneksi internet lalu coba lagi."
                    .to_string()
            }
            Self::Network(detail) => format!(
                "Tidak dapat terhubung ke layanan Gemini (kemungkinan offline): {}",
                detail
            ),
            Self::ProviderError(detail) => format!("Terjadi kendala pada layanan LLM: {}", detail),
        }
    }
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn generate(&self, request: &LlmRequest) -> Result<ClaudiaReply, LlmError>;
}

#[derive(Debug, Deserialize)]
struct RawToolRequest {
    action: Option<String>,
    target: Option<String>,
    value: Option<String>,
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawClaudiaReply {
    emotion: Option<String>,
    bubbles: Option<Vec<String>>,
    tool_request: Option<serde_json::Value>,
}

fn normalize_tool_request(raw: Option<serde_json::Value>) -> Option<ToolRequest> {
    let val = raw?;
    if val.is_null() {
        return None;
    }

    let parsed: RawToolRequest = serde_json::from_value(val).ok()?;
    let action = parsed.action?.trim().to_ascii_lowercase();
    if action.is_empty() {
        return None;
    }

    let reason = parsed
        .reason
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "Permintaan aksi lokal".to_string());

    let target = parsed
        .target
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());

    let value = parsed
        .value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    Some(ToolRequest {
        action,
        target,
        value,
        reason,
    })
}

fn strip_markdown_fence(input: &str) -> String {
    let trimmed = input.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }

    let mut lines = trimmed.lines();
    let _first = lines.next();
    let mut collected: Vec<&str> = lines.collect();
    if let Some(last) = collected.last() {
        if last.trim() == "```" {
            collected.pop();
        }
    }
    collected.join("\n").trim().to_string()
}

fn extract_json_object(input: &str) -> Option<&str> {
    let start = input.find('{')?;
    let end = input.rfind('}')?;
    if end > start {
        Some(&input[start..=end])
    } else {
        None
    }
}

fn normalize_parsed_reply(parsed: RawClaudiaReply, fallback_raw: &str) -> ClaudiaReply {
    let emotion = parsed
        .emotion
        .as_deref()
        .map(Emotion::from_str_lossy)
        .unwrap_or(Emotion::Neutral);

    let mut bubbles: Vec<String> = parsed
        .bubbles
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect();

    if bubbles.is_empty() {
        let fallback = fallback_raw.trim();
        if !fallback.is_empty() {
            bubbles.push(fallback.to_string());
        } else {
            bubbles.push("...".to_string());
        }
    }

    ClaudiaReply {
        emotion,
        bubbles,
        tool_request: normalize_tool_request(parsed.tool_request),
    }
}

pub fn parse_claudia_reply(raw: &str) -> ClaudiaReply {
    let cleaned = strip_markdown_fence(raw);

    if let Ok(parsed) = serde_json::from_str::<RawClaudiaReply>(&cleaned) {
        return normalize_parsed_reply(parsed, &cleaned);
    }

    if let Some(slice) = extract_json_object(&cleaned) {
        if let Ok(parsed) = serde_json::from_str::<RawClaudiaReply>(slice) {
            return normalize_parsed_reply(parsed, &cleaned);
        }
    }

    let fallback_text = if cleaned.is_empty() {
        raw.trim().to_string()
    } else {
        cleaned
    };

    ClaudiaReply {
        emotion: Emotion::Neutral,
        bubbles: vec![if fallback_text.is_empty() {
            "...".to_string()
        } else {
            fallback_text
        }],
        tool_request: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_json_reply() {
        let input = r#"{"emotion":"happy","bubbles":["Hai!","Ada yang bisa kubantu?"],"tool_request":null}"#;
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Happy);
        assert_eq!(parsed.bubbles, vec!["Hai!", "Ada yang bisa kubantu?"]);
        assert_eq!(parsed.tool_request, None);
    }

    #[test]
    fn parses_json_inside_markdown_code_fence() {
        let input = "```json\n{\"emotion\":\"thinking\",\"bubbles\":[\"Sebentar ya, aku cek dulu.\"],\"tool_request\":null}\n```";
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Thinking);
        assert_eq!(parsed.bubbles, vec!["Sebentar ya, aku cek dulu."]);
        assert_eq!(parsed.tool_request, None);
    }

    #[test]
    fn parses_valid_non_null_tool_request() {
        let input = r#"{
            "emotion":"happy",
            "bubbles":["Oke, aku skip ke lagu berikutnya ya."],
            "tool_request":{
                "action":"media_control",
                "target":"next",
                "value":null,
                "reason":"Lanjut ke lagu berikutnya sesuai permintaan"
            }
        }"#;
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Happy);
        assert_eq!(
            parsed.tool_request,
            Some(ToolRequest {
                action: "media_control".to_string(),
                target: Some("next".to_string()),
                value: None,
                reason: "Lanjut ke lagu berikutnya sesuai permintaan".to_string(),
            })
        );
    }

    #[test]
    fn ignores_invalid_tool_request_without_breaking_bubbles() {
        let input = r#"{
            "emotion":"neutral",
            "bubbles":["Halo Anzu!"],
            "tool_request":"unexpected-string"
        }"#;
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Neutral);
        assert_eq!(parsed.bubbles, vec!["Halo Anzu!"]);
        assert_eq!(parsed.tool_request, None);
    }

    #[test]
    fn falls_back_safely_on_plain_text() {
        let input = "Halo, maaf tadi formatnya tidak berbentuk JSON.";
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Neutral);
        assert_eq!(parsed.bubbles, vec![input]);
        assert_eq!(parsed.tool_request, None);
    }

    #[test]
    fn normalizes_unknown_emotion_and_empty_bubbles() {
        let input = r#"{"emotion":"excited","bubbles":["  ","   "],"tool_request":null}"#;
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Neutral);
        assert_eq!(parsed.bubbles.len(), 1);
    }
}
