use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::time::sleep;

use super::{parse_claudia_reply, ClaudiaReply, LlmError, LlmProvider, LlmRequest, MessageRole};

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const CONNECT_TIMEOUT_SECS: u64 = 10;
const REQUEST_TIMEOUT_SECS: u64 = 60;
const MAX_RETRIES: usize = 2;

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

    fn build_payload(&self, request: &LlmRequest) -> Value {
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

        json!({
            "system_instruction": {
                "parts": [{ "text": request.system_prompt }]
            },
            "contents": contents,
            "generationConfig": {
                "temperature": request.temperature,
                "maxOutputTokens": 1024,
                "thinkingConfig": {
                    "thinkingLevel": "LOW"
                },
                "responseMimeType": "application/json",
                "responseSchema": {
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
                }
            }
        })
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
        _ => Duration::from_millis(1800),
    }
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
        let model_name = self.model.trim();
        if model_name.is_empty() {
            return Err(LlmError::ProviderError("Model Gemini belum dikonfigurasi".to_string()));
        }

        let endpoint = format!("{}/{}:generateContent", GEMINI_API_BASE, model_name);
        let payload = self.build_payload(request);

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

                        return Ok(parse_claudia_reply(&text));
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
                    let sanitized = err.without_url().to_string();
                    eprintln!(
                        "[claudia][gemini] request error (timeout={}, connect={}): {}",
                        is_timeout, is_connect, sanitized
                    );
                    if is_timeout {
                        return Err(LlmError::Timeout);
                    }
                    return Err(LlmError::Network(sanitized));
                }
            }
        }

        Err(LlmError::ServiceUnavailable)
    }
}
