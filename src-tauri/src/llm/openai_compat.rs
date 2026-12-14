use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as StdError;
use std::time::{Duration, Instant};
use tokio::time::sleep;

use super::{parse_claudia_reply, ClaudiaReply, LlmError, LlmProvider, LlmRequest, MessageRole};

const CONNECT_TIMEOUT_SECS: u64 = 10;
const REQUEST_TIMEOUT_SECS: u64 = 60;
const MAX_RETRIES: usize = 2;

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

        json!({
            "model": self.model.trim(),
            "temperature": request.temperature,
            "messages": messages,
            "stream": false
        })
    }
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Option<Vec<ChatCompletionChoice>>,
    error: Option<ChatCompletionError>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionChoice {
    message: Option<ChatCompletionMessage>,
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
        let raw = self.generate_raw_text(request).await?;
        Ok(parse_claudia_reply(&raw))
    }

    async fn generate_raw_text(&self, request: &LlmRequest) -> Result<String, LlmError> {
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

                        let text = parsed
                            .choices
                            .and_then(|mut c| c.drain(..).next())
                            .and_then(|c| c.message)
                            .and_then(|m| m.content)
                            .unwrap_or_default();

                        if text.trim().is_empty() {
                            return Err(LlmError::ProviderError(
                                "Respons provider kosong".to_string(),
                            ));
                        }
                        return Ok(text);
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
