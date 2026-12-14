use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as StdError;
use std::time::{Duration, Instant};
use tokio::time::sleep;

use super::{parse_claudia_reply, ClaudiaReply, LlmError, LlmProvider, LlmRequest, MessageRole};

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const CONNECT_TIMEOUT_SECS: u64 = 10;
const REQUEST_TIMEOUT_SECS: u64 = 60;
const MAX_RETRIES: usize = 3;

pub struct GeminiProvider {
    client: Client,
    api_key: String,
    model: String,
}

impl GeminiProvider {
    pub fn new(api_key: String, model: String) -> Result<Self, LlmError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(|err| LlmError::ProviderError(err.to_string()))?;

        Ok(Self {
            client,
            api_key,
            model,
        })
    }

    fn build_payload(&self, request: &LlmRequest, with_claudia_schema: bool) -> Value {
        let contents: Vec<Value> = request
            .messages
            .iter()
            .map(|msg| {
                let role = match msg.role {
                    MessageRole::User => "user",
                    MessageRole::Assistant => "model",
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

                let mut parts = vec![json!({ "text": text })];
                if let Some(image) = &msg.image {
                    parts.push(json!({
                        "inlineData": {
                            "mimeType": image.mime_type,
                            "data": image.data_base64
                        }
                    }));
                }

                json!({
                    "role": role,
                    "parts": parts
                })
            })
            .collect();

        let mut generation_config = json!({
            "temperature": request.temperature,
            "maxOutputTokens": 1024,
            "thinkingConfig": {
                "thinkingLevel": "LOW"
            },
            "responseMimeType": "application/json"
        });

        if with_claudia_schema {
            if let Some(obj) = generation_config.as_object_mut() {
                obj.insert(
                    "responseSchema".to_string(),
                    json!({
                        "type": "OBJECT",
                        "properties": {
                            "emotion": {
                                "type": "STRING",
                                "enum": ["neutral", "happy", "thinking", "smug", "worried", "annoyed"]
                            },
                            "bubbles": {
                                "type": "ARRAY",
                                "items": { "type": "STRING" }
                            },
                            "sticker": {
                                "type": "STRING",
                                "nullable": true,
                                "enum": ["none", "cheer", "smug", "shy", "sleepy", "thinking", "pat"]
                            },
                            "tool_request": {
                                "type": "OBJECT",
                                "nullable": true,
                                "properties": {
                                    "action": {
                                        "type": "STRING",
                                        "enum": [
                                            "open_url",
                                            "media_control",
                                            "copy_to_clipboard",
                                            "set_focus_mode",
                                            "set_timer",
                                            "create_note",
                                            "launch_app"
                                        ]
                                    },
                                    "target": {
                                        "type": "STRING",
                                        "nullable": true
                                    },
                                    "value": {
                                        "type": "STRING",
                                        "nullable": true
                                    },
                                    "reason": {
                                        "type": "STRING"
                                    }
                                },
                                "required": ["action", "reason"]
                            }
                        },
                        "required": ["emotion", "bubbles"]
                    }),
                );
            }
        }

        json!({
            "system_instruction": {
                "parts": [{ "text": request.system_prompt }]
            },
            "contents": contents,
            "generationConfig": generation_config
        })
    }

    async fn send_generate_request(&self, payload: Value) -> Result<String, LlmError> {
        let model_name = self.model.trim();
        if model_name.is_empty() {
            return Err(LlmError::ProviderError("Model Gemini belum dikonfigurasi".to_string()));
        }

        let endpoint = format!("{}/{}:generateContent", GEMINI_API_BASE, model_name);

        for attempt in 0..=MAX_RETRIES {
            let started = Instant::now();
            eprintln!(
                "[claudia][gemini] sending request to model '{}' (attempt {}/{})",
                model_name,
                attempt + 1,
                MAX_RETRIES + 1
            );

            let response = self
                .client
                .post(&endpoint)
                .header("x-goog-api-key", &self.api_key)
                .json(&payload)
                .send()
                .await;

            match response {
                Ok(resp) => {
                    let status = resp.status();
                    eprintln!(
                        "[claudia][gemini] received HTTP {} in {}ms",
                        status.as_u16(),
                        started.elapsed().as_millis()
                    );
                    if status.is_success() {
                        let parsed: GeminiResponse = resp
                            .json()
                            .await
                            .map_err(|err| LlmError::ProviderError(err.to_string()))?;

                        let text = parsed
                            .candidates
                            .and_then(|mut c| c.drain(..).next())
                            .and_then(|c| c.content)
                            .and_then(|c| c.parts)
                            .map(|parts| {
                                parts
                                    .into_iter()
                                    .filter_map(|p| p.text)
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            })
                            .unwrap_or_default();

                        if text.trim().is_empty() {
                            return Err(LlmError::ProviderError(
                                "Respons Gemini kosong".to_string(),
                            ));
                        }

                        return Ok(text);
                    }

                    let body_text = resp.text().await.unwrap_or_default();
                    let err = map_http_error(status, &body_text);
                    let is_retryable = matches!(
                        err,
                        LlmError::RateLimited | LlmError::ServiceUnavailable
                    );
                    if is_retryable && attempt < MAX_RETRIES {
                        sleep(backoff_delay(attempt)).await;
                        continue;
                    }
                    return Err(err);
                }
                Err(err) => {
                    let is_timeout = err.is_timeout();
                    let is_connect = err.is_connect();
                    let sanitized_err = err.without_url();
                    let detail = format_error_chain(&sanitized_err);
                    eprintln!(
                        "[claudia][gemini] request error (timeout={}, connect={}): {}",
                        is_timeout, is_connect, detail
                    );
                    if !is_timeout && attempt < MAX_RETRIES {
                        sleep(backoff_delay(attempt)).await;
                        continue;
                    }
                    if is_timeout {
                        return Err(LlmError::Timeout);
                    }
                    return Err(LlmError::Network(detail));
                }
            }
        }

        Err(LlmError::ServiceUnavailable)
    }
}

#[derive(Debug, Deserialize)]
struct GeminiResponse {
    candidates: Option<Vec<GeminiCandidate>>,
    error: Option<GeminiErrorBody>,
}

#[derive(Debug, Deserialize)]
struct GeminiCandidate {
    content: Option<GeminiContent>,
}

#[derive(Debug, Deserialize)]
struct GeminiContent {
    parts: Option<Vec<GeminiPart>>,
}

#[derive(Debug, Deserialize)]
struct GeminiPart {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiErrorBody {
    message: Option<String>,
}

fn backoff_delay(attempt: usize) -> Duration {
    match attempt {
        0 => Duration::from_millis(800),
        1 => Duration::from_millis(1600),
        _ => Duration::from_millis(2800),
    }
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

fn map_http_error(status: StatusCode, body_text: &str) -> LlmError {
    if status == StatusCode::TOO_MANY_REQUESTS {
        return LlmError::RateLimited;
    }
    if status == StatusCode::SERVICE_UNAVAILABLE {
        return LlmError::ServiceUnavailable;
    }

    let parsed_message = serde_json::from_str::<GeminiResponse>(body_text)
        .ok()
        .and_then(|resp| resp.error)
        .and_then(|err| err.message)
        .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));

    let lower = parsed_message.to_ascii_lowercase();
    if status == StatusCode::UNAUTHORIZED
        || status == StatusCode::FORBIDDEN
        || (status == StatusCode::BAD_REQUEST && lower.contains("api key"))
    {
        return LlmError::InvalidApiKey;
    }

    LlmError::ProviderError(parsed_message)
}

#[async_trait]
impl LlmProvider for GeminiProvider {
    async fn generate(&self, request: &LlmRequest) -> Result<ClaudiaReply, LlmError> {
        let payload = self.build_payload(request, true);
        let text = self.send_generate_request(payload).await?;
        Ok(parse_claudia_reply(&text))
    }

    async fn generate_raw_text(&self, request: &LlmRequest) -> Result<String, LlmError> {
        let payload = self.build_payload(request, false);
        self.send_generate_request(payload).await
    }
}
