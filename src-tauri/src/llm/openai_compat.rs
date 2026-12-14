use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as StdError;
use std::time::{Duration, Instant};
use tokio::time::sleep;

use super::ollama_manager::is_local_ollama_url;
use super::{
    parse_claudia_reply, try_parse_claudia_reply, ClaudiaReply, LlmError, LlmProvider, LlmRequest,
    MessageRole,
};

const CONNECT_TIMEOUT_SECS: u64 = 10;
const REQUEST_TIMEOUT_SECS: u64 = 60;
const MAX_RETRIES: usize = 2;
const DEFAULT_MAX_TOKENS: u32 = 1024;

pub struct OpenAiCompatibleProvider {
    client: Client,
    base_url: String,
    model: String,
    api_key: Option<String>,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        base_url: String,
        model: String,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(|err| LlmError::ProviderError(err.to_string()))?;

        Ok(Self {
            client,
            base_url,
            model,
            api_key,
        })
    }

    fn build_payload(&self, request: &LlmRequest) -> Value {
        let mut messages = vec![json!({
            "role": "system",
            "content": request.system_prompt
        })];

        for msg in &request.messages {
            let role = match msg.role {
                MessageRole::User => "user",
                MessageRole::Assistant => "assistant",
            };

            let mut text = match &msg.reply_to_snippet {
                Some(snippet) if !snippet.is_empty() => {
                    format!("[Membalas: \"{}\"]\n{}", snippet, msg.content)
                }
                _ => msg.content.clone(),
            };
            if let Some(extra) = &msg.extra_context {
                if !extra.trim().is_empty() {
                    text = format!("{}\n\n{}", extra.trim(), text);
                }
            }

            if let Some(image) = &msg.image {
                let data_uri = format!("data:{};base64,{}", image.mime_type, image.data_base64);
                messages.push(json!({
                    "role": role,
                    "content": [
                        { "type": "text", "text": text },
                        { "type": "image_url", "image_url": { "url": data_uri } }
                    ]
                }));
            } else {
                messages.push(json!({
                    "role": role,
                    "content": text
                }));
            }
        }

        let mut payload = json!({
            "model": self.model.trim(),
            "temperature": request.temperature,
            "max_tokens": DEFAULT_MAX_TOKENS,
            "messages": messages,
            "stream": false
        });

        if is_local_ollama_url(&self.base_url) {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("reasoning_effort".to_string(), json!("none"));
                obj.insert("response_format".to_string(), json!({ "type": "json_object" }));
            }
        }

        payload
    }

    async fn request_completion(&self, request: &LlmRequest) -> Result<RawCompletionOutput, LlmError> {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(LlmError::ProviderError(
                "Base URL OpenAI-compatible belum diatur.".to_string(),
            ));
        }
        if self.model.trim().is_empty() {
            return Err(LlmError::ProviderError(
                "Model OpenAI-compatible belum diatur.".to_string(),
            ));
        }

        let endpoint = format!("{}/chat/completions", base);
        let payload = self.build_payload(request);

        for attempt in 0..=MAX_RETRIES {
            let started = Instant::now();
            eprintln!(
                "[claudia][openai_compat] sending request to '{}' (model '{}', attempt {}/{})",
                endpoint,
                self.model.trim(),
                attempt + 1,
                MAX_RETRIES + 1
            );

            let mut req_builder = self.client.post(&endpoint).json(&payload);
            if let Some(key) = &self.api_key {
                if !key.trim().is_empty() {
                    req_builder = req_builder.bearer_auth(key.trim());
                }
            }

            match req_builder.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    eprintln!(
                        "[claudia][openai_compat] received HTTP {} in {}ms",
                        status.as_u16(),
                        started.elapsed().as_millis()
                    );

                    if status.is_success() {
                        let parsed: ChatCompletionResponse = resp
                            .json()
                            .await
                            .map_err(|err| LlmError::ProviderError(err.to_string()))?;

                        let choice = parsed.choices.and_then(|mut c| c.drain(..).next());
                        let finish_reason = choice.as_ref().and_then(|c| c.finish_reason.clone());
                        let text = choice
                            .and_then(|c| c.message)
                            .and_then(|m| m.content)
                            .unwrap_or_default();

                        if text.trim().is_empty() {
                            return Err(LlmError::ProviderError(
                                "Respons provider kosong".to_string(),
                            ));
                        }
                        return Ok(RawCompletionOutput {
                            text,
                            finish_reason,
                        });
                    }

                    let body = resp.text().await.unwrap_or_default();
                    let err = map_http_error(status, &body);
                    let is_retryable =
                        matches!(err, LlmError::RateLimited | LlmError::ServiceUnavailable);
                    if is_retryable && attempt < MAX_RETRIES {
                        sleep(Duration::from_millis(800 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    return Err(err);
                }
                Err(err) => {
                    let is_timeout = err.is_timeout();
                    let is_connect = err.is_connect();
                    let sanitized = err.without_url();
                    let detail = format_error_chain(&sanitized);
                    eprintln!(
                        "[claudia][openai_compat] request error (timeout={}, connect={}): {}",
                        is_timeout, is_connect, detail
                    );

                    if is_timeout {
                        return Err(LlmError::Timeout);
                    }
                    if is_connect {
                        return Err(LlmError::Network(
                            "Tidak dapat terhubung ke endpoint lokal. Pastikan server Ollama/OpenAI-compatible sedang berjalan.".to_string(),
                        ));
                    }
                    if attempt < MAX_RETRIES {
                        sleep(Duration::from_millis(800)).await;
                        continue;
                    }
                    return Err(LlmError::Network(detail));
                }
            }
        }

        Err(LlmError::ServiceUnavailable)
    }
}

struct RawCompletionOutput {
    text: String,
    finish_reason: Option<String>,
}

fn resolve_completion_reply(
    raw_text: &str,
    finish_reason: Option<&str>,
) -> Result<ClaudiaReply, LlmError> {
    if finish_reason == Some("length") {
        return try_parse_claudia_reply(raw_text).ok_or_else(|| {
            LlmError::ProviderError(
                "Output model terpotong karena batas token sebelum JSON selesai. Coba kirim ulang atau mulai sesi obrolan baru."
                    .to_string(),
            )
        });
    }

    Ok(parse_claudia_reply(raw_text))
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Option<Vec<ChatCompletionChoice>>,
    error: Option<ChatCompletionError>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionChoice {
    message: Option<ChatCompletionMessage>,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionError {
    message: Option<String>,
}

fn format_error_chain(err: &reqwest::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut current = err.source();
    while let Some(cause) = current {
        parts.push(cause.to_string());
        current = cause.source();
    }
    parts.join(": ")
}

fn map_http_error(status: StatusCode, body: &str) -> LlmError {
    if status == StatusCode::TOO_MANY_REQUESTS {
        return LlmError::RateLimited;
    }
    if status == StatusCode::SERVICE_UNAVAILABLE {
        return LlmError::ServiceUnavailable;
    }

    let detail = serde_json::from_str::<ChatCompletionResponse>(body)
        .ok()
        .and_then(|r| r.error)
        .and_then(|e| e.message)
        .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));

    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return LlmError::InvalidApiKey;
    }

    LlmError::ProviderError(detail)
}

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    async fn generate(&self, request: &LlmRequest) -> Result<ClaudiaReply, LlmError> {
        let output = self.request_completion(request).await?;
        resolve_completion_reply(&output.text, output.finish_reason.as_deref())
    }

    async fn generate_raw_text(&self, request: &LlmRequest) -> Result<String, LlmError> {
        let output = self.request_completion(request).await?;
        Ok(output.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::LlmMessage;

    fn sample_request() -> LlmRequest {
        LlmRequest {
            system_prompt: "You are Claudia.".to_string(),
            messages: vec![LlmMessage {
                role: MessageRole::User,
                content: "Halo".to_string(),
                reply_to_snippet: None,
                extra_context: None,
                image: None,
            }],
            temperature: 0.7,
        }
    }

    #[test]
    fn includes_reasoning_effort_none_and_max_tokens_for_local_ollama() {
        let provider = OpenAiCompatibleProvider::new(
            "http://localhost:11434/v1".to_string(),
            "qwen3.5:4b".to_string(),
            None,
        )
        .expect("provider should build");
        let payload = provider.build_payload(&sample_request());
        assert_eq!(payload.get("reasoning_effort"), Some(&json!("none")));
        assert_eq!(
            payload.get("response_format"),
            Some(&json!({ "type": "json_object" }))
        );
        assert_eq!(payload.get("max_tokens"), Some(&json!(1024)));
    }

    #[test]
    fn omits_reasoning_effort_field_for_remote_endpoint() {
        let provider = OpenAiCompatibleProvider::new(
            "https://api.openai.com/v1".to_string(),
            "gpt-4o-mini".to_string(),
            None,
        )
        .expect("provider should build");
        let payload = provider.build_payload(&sample_request());
        assert!(payload.get("reasoning_effort").is_none());
        assert_eq!(payload.get("max_tokens"), Some(&json!(1024)));
    }

    #[test]
    fn returns_clear_error_when_truncated_by_length_limit() {
        let truncated = r#"{"emotion": "happy","bubbles"#;
        let err = resolve_completion_reply(truncated, Some("length"))
            .expect_err("truncated JSON with finish_reason=length should return error");
        assert!(matches!(err, LlmError::ProviderError(_)));
        assert!(err.to_user_message().contains("terpotong"));
    }

    #[test]
    fn accepts_valid_json_even_if_finish_reason_is_length() {
        let complete = r#"{"emotion":"happy","bubbles":["Hai Anzu!"],"sticker":null,"tool_request":null}"#;
        let reply = resolve_completion_reply(complete, Some("length"))
            .expect("valid JSON should parse even if finish_reason=length");
        assert_eq!(reply.bubbles, vec!["Hai Anzu!"]);
    }
}
