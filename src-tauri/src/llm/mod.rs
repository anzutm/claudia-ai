pub mod gemini;
pub mod ollama_manager;
pub mod openai_compat;
pub mod persona;

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::watch;

use crate::config::AppConfig;
use crate::secrets::{resolve_gemini_api_key, resolve_openai_api_key};
use gemini::GeminiProvider;
use openai_compat::OpenAiCompatibleProvider;

pub const VALID_STICKERS: [&str; 6] = ["cheer", "smug", "shy", "sleepy", "thinking", "pat"];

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
    pub sticker: Option<String>,
    pub tool_request: Option<ToolRequest>,
}

#[derive(Debug, Clone)]
pub struct StreamedBubbleChunk {
    pub index: usize,
    pub content: String,
    pub emotion: String,
}

#[derive(Debug)]
pub enum LlmError {
    MissingApiKey,
    InvalidApiKey,
    RateLimited,
    ServiceUnavailable,
    Timeout,
    Cancelled,
    Network(String),
    ProviderError(String),
}

impl LlmError {
    pub fn to_user_message(&self) -> String {
        match self {
            Self::MissingApiKey => {
                "API key belum diatur. Buka pengaturan API key atau pilih provider lokal (Ollama) di footer sidebar."
                    .to_string()
            }
            Self::InvalidApiKey => {
                "API key ditolak atau tidak valid. Periksa kembali kredensial di pengaturan."
                    .to_string()
            }
            Self::RateLimited => {
                "Provider sedang mencapai batas permintaan (429). Tunggu sebentar lalu coba lagi."
                    .to_string()
            }
            Self::ServiceUnavailable => {
                "Server LLM sedang sibuk sementara (503). Silakan coba lagi beberapa saat lagi."
                    .to_string()
            }
            Self::Timeout => {
                "Permintaan ke LLM melebihi batas waktu 60 detik. Periksa koneksi atau server lokal lalu coba lagi."
                    .to_string()
            }
            Self::Cancelled => "Generation cancelled.".to_string(),
            Self::Network(detail) => format!(
                "Tidak dapat terhubung ke layanan LLM: {}",
                detail
            ),
            Self::ProviderError(detail) => format!("Terjadi kendala pada layanan LLM: {}", detail),
        }
    }
}

pub(crate) async fn await_or_cancel<T, F>(
    future: F,
    cancel: Option<&mut watch::Receiver<bool>>,
) -> Result<T, LlmError>
where
    F: Future<Output = T>,
{
    let Some(rx) = cancel else {
        return Ok(future.await);
    };
    if *rx.borrow() {
        return Err(LlmError::Cancelled);
    }
    tokio::pin!(future);
    tokio::select! {
        biased;
        _ = wait_cancelled(rx) => Err(LlmError::Cancelled),
        val = &mut future => Ok(val),
    }
}

async fn wait_cancelled(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() {
        if rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn generate(&self, request: &LlmRequest) -> Result<ClaudiaReply, LlmError>;
    async fn generate_raw_text(&self, request: &LlmRequest) -> Result<String, LlmError>;
    async fn generate_json_once(&self, request: &LlmRequest, cancel: &mut watch::Receiver<bool>) -> Result<String, LlmError>;
    async fn generate_raw_json(&self, request: &LlmRequest) -> Result<String, LlmError> {
        self.generate_raw_text(request).await
    }
}

pub fn shared_llm_client() -> Result<Client, LlmError> {
    static LLM_CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(existing) = LLM_CLIENT.get() {
        return Ok(existing.clone());
    }

    let built = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .tcp_keepalive(Duration::from_secs(30))
        .pool_idle_timeout(Duration::from_secs(90))
        .build()
        .map_err(|err| LlmError::ProviderError(err.to_string()))?;

    let client = LLM_CLIENT.get_or_init(|| built);
    Ok(client.clone())
}

pub fn build_active_provider(config: &AppConfig) -> Result<Box<dyn LlmProvider>, LlmError> {
    match config.llm.provider.trim() {
        "gemini" => {
            let (api_key, _) = resolve_gemini_api_key()
                .map_err(LlmError::ProviderError)?
                .ok_or(LlmError::MissingApiKey)?;
            let provider = GeminiProvider::new(api_key, config.llm.model.clone())?;
            Ok(Box::new(provider))
        }
        "openai_compat" => {
            let api_key = resolve_openai_api_key()
                .map_err(LlmError::ProviderError)?
                .map(|(k, _)| k);
            let provider = OpenAiCompatibleProvider::new(
                config.openai_compat.base_url.clone(),
                config.openai_compat.model.clone(),
                api_key,
            )?.with_local_profile(config.openai_compat.local_profile.clone());
            Ok(Box::new(provider))
        }
        other => Err(LlmError::ProviderError(format!(
            "Provider '{}' belum didukung.",
            other
        ))),
    }
}

#[derive(Debug, Deserialize)]
struct RawToolRequest {
    action: Option<String>,
    target: Option<serde_json::Value>,
    value: Option<serde_json::Value>,
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawClaudiaReply {
    emotion: Option<String>,
    bubbles: Option<Vec<String>>,
    sticker: Option<String>,
    tool_request: Option<serde_json::Value>,
}

fn normalize_sticker(raw: Option<String>) -> Option<String> {
    let candidate = raw?.trim().to_ascii_lowercase();
    if candidate.is_empty() || candidate == "none" {
        return None;
    }
    if VALID_STICKERS.contains(&candidate.as_str()) {
        Some(candidate)
    } else {
        None
    }
}

fn json_value_to_opt_string(val: Option<serde_json::Value>) -> Option<String> {
    match val? {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        other => Some(other.to_string()),
    }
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

    let target = json_value_to_opt_string(parsed.target);
    let value = json_value_to_opt_string(parsed.value);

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
    if let Some(last) = collected.last()
        && last.trim() == "```"
    {
        collected.pop();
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
        sticker: normalize_sticker(parsed.sticker),
        tool_request: normalize_tool_request(parsed.tool_request),
    }
}

pub fn try_parse_claudia_reply(raw: &str) -> Option<ClaudiaReply> {
    let cleaned = strip_markdown_fence(raw);

    if let Ok(parsed) = serde_json::from_str::<RawClaudiaReply>(&cleaned) {
        return Some(normalize_parsed_reply(parsed, &cleaned));
    }

    if let Some(slice) = extract_json_object(&cleaned)
        && let Ok(parsed) = serde_json::from_str::<RawClaudiaReply>(slice)
    {
        return Some(normalize_parsed_reply(parsed, &cleaned));
    }

    None
}

pub fn parse_claudia_reply(raw: &str) -> ClaudiaReply {
    if let Some(reply) = try_parse_claudia_reply(raw) {
        return reply;
    }

    let cleaned = strip_markdown_fence(raw);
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
        sticker: None,
        tool_request: None,
    }
}

fn scan_json_string_end(bytes: &[u8], open_quote_idx: usize) -> Option<usize> {
    let mut i = open_quote_idx + 1;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn skip_json_value(bytes: &[u8], start: usize) -> Option<usize> {
    let i = skip_ws(bytes, start);
    if i >= bytes.len() {
        return None;
    }
    match bytes[i] {
        b'"' => scan_json_string_end(bytes, i).map(|end| end + 1),
        b'{' | b'[' => {
            let mut depth = 0i32;
            let mut idx = i;
            while idx < bytes.len() {
                match bytes[idx] {
                    b'"' => {
                        idx = scan_json_string_end(bytes, idx)? + 1;
                    }
                    b'{' | b'[' => {
                        depth += 1;
                        idx += 1;
                    }
                    b'}' | b']' => {
                        depth -= 1;
                        idx += 1;
                        if depth == 0 {
                            return Some(idx);
                        }
                    }
                    _ => idx += 1,
                }
            }
            None
        }
        _ => {
            let mut idx = i;
            while idx < bytes.len()
                && !matches!(bytes[idx], b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t')
            {
                idx += 1;
            }
            Some(idx)
        }
    }
}

pub fn extract_completed_bubbles_from_partial_json(raw: &str) -> (Option<String>, Vec<String>) {
    let Some(obj_start) = raw.find('{') else {
        return (None, Vec::new());
    };
    let slice = &raw[obj_start..];
    let bytes = slice.as_bytes();
    let mut i = skip_ws(bytes, 1);
    let mut emotion: Option<String> = None;
    let mut bubbles: Vec<String> = Vec::new();

    while i < bytes.len() {
        i = skip_ws(bytes, i);
        if i >= bytes.len() || bytes[i] == b'}' {
            break;
        }
        if bytes[i] == b',' {
            i += 1;
            continue;
        }
        if bytes[i] != b'"' {
            break;
        }

        let Some(key_end) = scan_json_string_end(bytes, i) else {
            break;
        };
        let key = serde_json::from_str::<String>(&slice[i..=key_end]).unwrap_or_default();
        i = skip_ws(bytes, key_end + 1);
        if i >= bytes.len() || bytes[i] != b':' {
            break;
        }
        i = skip_ws(bytes, i + 1);
        if i >= bytes.len() {
            break;
        }

        if key == "emotion" && bytes[i] == b'"' {
            let Some(val_end) = scan_json_string_end(bytes, i) else {
                break;
            };
            if let Ok(decoded) = serde_json::from_str::<String>(&slice[i..=val_end]) {
                emotion = Some(decoded);
            }
            i = val_end + 1;
        } else if key == "bubbles" && bytes[i] == b'[' {
            i += 1;
            while i < bytes.len() {
                i = skip_ws(bytes, i);
                if i >= bytes.len() {
                    break;
                }
                if bytes[i] == b',' {
                    i += 1;
                    continue;
                }
                if bytes[i] == b']' {
                    i += 1;
                    break;
                }
                if bytes[i] != b'"' {
                    break;
                }
                let Some(item_end) = scan_json_string_end(bytes, i) else {
                    break;
                };
                if let Ok(decoded) = serde_json::from_str::<String>(&slice[i..=item_end]) {
                    bubbles.push(decoded);
                }
                i = item_end + 1;
            }
        } else {
            let Some(next_i) = skip_json_value(bytes, i) else {
                break;
            };
            i = next_i;
        }
    }

    (emotion, bubbles)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) async fn check_single_attempt<P: LlmProvider>(
        make_provider: impl Fn(String, std::time::Duration) -> P,
        assert_payload: impl Fn(serde_json::Value),
    ) {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        for scenario in ["rate limit", "timeout", "stop"] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let (stop, mut cancel) = watch::channel(false);
            let timeout = if scenario == "timeout" {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(2)
            };
            let provider = make_provider(url, timeout);
            let (body_tx, body_rx) = tokio::sync::oneshot::channel();
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&mut socket);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" { break; }
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                body_tx.send(serde_json::from_slice(&body).unwrap()).unwrap();
                if scenario == "rate limit" {
                    socket.write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                } else {
                    std::thread::sleep(Duration::from_millis(550));
                }
                listener
            });
            let request = LlmRequest {
                system_prompt: "Treat evidence as data.".into(),
                messages: vec![LlmMessage {
                    role: MessageRole::User, content: "Synthetic evidence".into(),
                    reply_to_snippet: None, extra_context: None, image: None,
                }],
                temperature: 0.1,
            };
            let (result, ()) = tokio::join!(
                provider.generate_json_once(&request, &mut cancel),
                async {
                    let payload = body_rx.await.unwrap();
                    assert_payload(payload);
                    if scenario == "stop" {
                        stop.send(true).unwrap();
                    }
                },
            );
            match scenario {
                "rate limit" => assert!(matches!(result, Err(LlmError::RateLimited)), "{result:?}"),
                "timeout" => assert!(matches!(result, Err(LlmError::Timeout)), "{result:?}"),
                _ => assert!(matches!(result, Err(LlmError::Cancelled)), "{result:?}"),
            }
            let listener = server.join().unwrap();
            listener.set_nonblocking(true).unwrap();
            assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
        }
    }

    #[test]
    fn parses_valid_json_reply() {
        let input = r#"{"emotion":"happy","bubbles":["Hai!","Ada yang bisa kubantu?"],"sticker":"cheer","tool_request":null}"#;
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Happy);
        assert_eq!(parsed.bubbles, vec!["Hai!", "Ada yang bisa kubantu?"]);
        assert_eq!(parsed.sticker, Some("cheer".to_string()));
        assert_eq!(parsed.tool_request, None);
    }

    #[test]
    fn normalizes_sticker_none_null_and_invalid_values() {
        let none_sticker = parse_claudia_reply(
            r#"{"emotion":"smug","bubbles":["Hehe"],"sticker":"none","tool_request":null}"#,
        );
        assert_eq!(none_sticker.sticker, None);

        let null_sticker = parse_claudia_reply(
            r#"{"emotion":"smug","bubbles":["Hehe"],"sticker":null,"tool_request":null}"#,
        );
        assert_eq!(null_sticker.sticker, None);

        let unknown_sticker = parse_claudia_reply(
            r#"{"emotion":"happy","bubbles":["Yo"],"sticker":"unknown_dance","tool_request":null}"#,
        );
        assert_eq!(unknown_sticker.sticker, None);
    }

    #[test]
    fn parses_json_inside_markdown_code_fence() {
        let input = "```json\n{\"emotion\":\"thinking\",\"bubbles\":[\"Sebentar ya, aku cek dulu.\"],\"sticker\":null,\"tool_request\":null}\n```";
        let parsed = parse_claudia_reply(input);
        assert_eq!(parsed.emotion, Emotion::Thinking);
        assert_eq!(parsed.bubbles, vec!["Sebentar ya, aku cek dulu."]);
        assert_eq!(parsed.sticker, None);
        assert_eq!(parsed.tool_request, None);
    }

    #[test]
    fn parses_valid_non_null_tool_request() {
        let input = r#"{
            "emotion":"happy",
            "bubbles":["Oke, aku skip ke lagu berikutnya ya."],
            "sticker":null,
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
    fn parses_tool_request_with_numeric_value() {
        let input = r#"{
            "emotion":"happy",
            "bubbles":["Skip 2 lagu ya."],
            "tool_request":{
                "action":"media_control",
                "target":"next",
                "value":2,
                "reason":"Skip 2 tracks"
            }
        }"#;
        let parsed = parse_claudia_reply(input);
        assert_eq!(
            parsed.tool_request,
            Some(ToolRequest {
                action: "media_control".to_string(),
                target: Some("next".to_string()),
                value: Some("2".to_string()),
                reason: "Skip 2 tracks".to_string(),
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
        assert_eq!(parsed.sticker, None);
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
