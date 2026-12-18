use async_trait::async_trait;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as StdError;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::time::sleep;

use super::{
    await_or_cancel, extract_completed_bubbles_from_partial_json, parse_claudia_reply,
    shared_llm_client, try_parse_claudia_reply, ClaudiaReply, Emotion, LlmError, LlmProvider,
    LlmRequest, MessageRole, StreamedBubbleChunk,
};

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const MAX_RETRIES: usize = 3;

#[derive(Clone, Copy)]
enum GeminiOutputMode {
    ClaudiaSchema,
    JsonObject,
    PlainText,
}

fn supports_thinking_level(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    lower.starts_with("gemini-3") || lower.starts_with("gemini-4")
}

pub struct GeminiProvider {
    client: Client,
    api_base: String,
    api_key: String,
    model: String,
}

impl GeminiProvider {
    pub fn new(api_key: String, model: String) -> Result<Self, LlmError> {
        let client = shared_llm_client()?;

        Ok(Self {
            client,
            api_base: GEMINI_API_BASE.to_string(),
            api_key,
            model,
        })
    }

    #[cfg(test)]
    pub(crate) fn with_base_url(api_base: String, api_key: String, model: String) -> Result<Self, LlmError> {
        let client = shared_llm_client()?;
        Ok(Self {
            client,
            api_base,
            api_key,
            model,
        })
    }

    fn build_payload(&self, request: &LlmRequest, mode: GeminiOutputMode) -> Value {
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
                if let Some(extra) = &msg.extra_context
                    && !extra.trim().is_empty()
                {
                    text = format!("{}\n\n{}", extra.trim(), text);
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
            "maxOutputTokens": 1024
        });

        if let Some(obj) = generation_config.as_object_mut() {
            if supports_thinking_level(&self.model) {
                obj.insert(
                    "thinkingConfig".to_string(),
                    json!({
                        "thinkingLevel": "LOW"
                    }),
                );
            }
            if matches!(mode, GeminiOutputMode::ClaudiaSchema | GeminiOutputMode::JsonObject) {
                obj.insert("responseMimeType".to_string(), json!("application/json"));
            }
            if matches!(mode, GeminiOutputMode::ClaudiaSchema) {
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
                                        "enum": crate::actions::catalog::names(
                                            request.system_prompt.contains("- launch_app:") && !request.system_prompt.contains("- web_search:"),
                                        )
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

    async fn send_generate_request(
        &self,
        payload: Value,
        mut cancel: Option<&mut watch::Receiver<bool>>,
        retries: usize,
    ) -> Result<String, LlmError> {
        let model_name = self.model.trim();
        if model_name.is_empty() {
            return Err(LlmError::ProviderError("Model Gemini belum dikonfigurasi".to_string()));
        }

        let endpoint = format!(
            "{}/{}:generateContent",
            self.api_base.trim_end_matches('/'),
            model_name
        );

        for attempt in 0..=retries {
            let started = Instant::now();
            eprintln!(
                "[claudia][gemini] sending request to model '{}' (attempt {}/{})",
                model_name,
                attempt + 1,
                retries + 1
            );

            let response = await_or_cancel(
                self.client
                    .post(&endpoint)
                    .header("x-goog-api-key", &self.api_key)
                    .json(&payload)
                    .send(),
                cancel.as_deref_mut(),
            )
            .await?;

            match response {
                Ok(resp) => {
                    let status = resp.status();
                    eprintln!(
                        "[claudia][gemini] received HTTP {} in {}ms",
                        status.as_u16(),
                        started.elapsed().as_millis()
                    );
                    if status.is_success() {
                        let parsed: GeminiResponse =
                            await_or_cancel(resp.json(), cancel.as_deref_mut())
                                .await?
                                .map_err(|err| LlmError::ProviderError(err.to_string()))?;

                        let (text, finish) = extract_gemini_text_and_finish(parsed);
                        if retries == 0 && finish.as_deref() != Some("STOP") {
                            return Err(LlmError::ProviderError("Gemini did not finish the investigation response.".into()));
                        }
                        if text.trim().is_empty() {
                            return Err(LlmError::ProviderError(
                                "Respons Gemini kosong".to_string(),
                            ));
                        }

                        return Ok(text);
                    }

                    let body_text = await_or_cancel(resp.text(), cancel.as_deref_mut())
                        .await?
                        .unwrap_or_default();
                    let err = map_http_error(status, &body_text);
                    let is_retryable = matches!(
                        err,
                        LlmError::RateLimited | LlmError::ServiceUnavailable
                    );
                    if is_retryable && attempt < retries {
                        await_or_cancel(sleep(backoff_delay(attempt)), cancel.as_deref_mut())
                            .await?;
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
                    if !is_timeout && attempt < retries {
                        await_or_cancel(sleep(backoff_delay(attempt)), cancel.as_deref_mut())
                            .await?;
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

    pub async fn generate_cancellable(
        &self,
        request: &LlmRequest,
        cancel: Option<&mut watch::Receiver<bool>>,
    ) -> Result<ClaudiaReply, LlmError> {
        let payload = self.build_payload(request, GeminiOutputMode::ClaudiaSchema);
        let text = self.send_generate_request(payload, cancel, MAX_RETRIES).await?;
        Ok(parse_claudia_reply(&text))
    }

    pub async fn generate_with_stream<F>(
        &self,
        request: &LlmRequest,
        mut cancel: Option<&mut watch::Receiver<bool>>,
        mut on_bubble: F,
    ) -> Result<ClaudiaReply, LlmError>
    where
        F: FnMut(StreamedBubbleChunk) + Send,
    {
        let model_name = self.model.trim();
        if model_name.is_empty() {
            return Err(LlmError::ProviderError(
                "Model Gemini belum dikonfigurasi".to_string(),
            ));
        }

        let endpoint = format!(
            "{}/{}:streamGenerateContent?alt=sse",
            self.api_base.trim_end_matches('/'),
            model_name
        );
        let payload = self.build_payload(request, GeminiOutputMode::ClaudiaSchema);

        for attempt in 0..=MAX_RETRIES {
            let started = Instant::now();
            eprintln!(
                "[claudia][gemini] streaming request to model '{}' (attempt {}/{})",
                model_name,
                attempt + 1,
                MAX_RETRIES + 1
            );

            let response = await_or_cancel(
                self.client
                    .post(&endpoint)
                    .header("x-goog-api-key", &self.api_key)
                    .json(&payload)
                    .send(),
                cancel.as_deref_mut(),
            )
            .await?;

            match response {
                Ok(mut resp) => {
                    let status = resp.status();
                    if !status.is_success() {
                        eprintln!(
                            "[claudia][gemini] stream HTTP {} in {}ms",
                            status.as_u16(),
                            started.elapsed().as_millis()
                        );
                        let body_text = await_or_cancel(resp.text(), cancel.as_deref_mut())
                            .await?
                            .unwrap_or_default();
                        let err = map_http_error(status, &body_text);
                        let is_retryable = matches!(
                            err,
                            LlmError::RateLimited | LlmError::ServiceUnavailable
                        );
                        if is_retryable && attempt < MAX_RETRIES {
                            await_or_cancel(sleep(backoff_delay(attempt)), cancel.as_deref_mut())
                                .await?;
                            continue;
                        }
                        return Err(err);
                    }

                    let is_sse = resp
                        .headers()
                        .get(CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .map(|ct| ct.to_ascii_lowercase().contains("text/event-stream"))
                        .unwrap_or(false);

                    if !is_sse {
                        let parsed: GeminiResponse =
                            await_or_cancel(resp.json(), cancel.as_deref_mut())
                                .await?
                                .map_err(|err| LlmError::ProviderError(err.to_string()))?;
                        let (text, finish_reason) = extract_gemini_text_and_finish(parsed);
                        if text.trim().is_empty() {
                            return Err(LlmError::ProviderError(
                                "Respons Gemini kosong".to_string(),
                            ));
                        }
                        return resolve_gemini_reply(&text, finish_reason.as_deref());
                    }

                    let mut line_buf: Vec<u8> = Vec::new();
                    let mut accumulated = String::new();
                    let mut finish_reason: Option<String> = None;
                    let mut emitted_count = 0usize;

                    let mut process_sse_line = |raw_line: &[u8]| -> Result<(), LlmError> {
                        let line = String::from_utf8_lossy(raw_line);
                        let trimmed = line.trim();
                        if trimmed.is_empty() || !trimmed.starts_with("data:") {
                            return Ok(());
                        }
                        let data_part = trimmed["data:".len()..].trim();
                        if data_part.is_empty() || data_part == "[DONE]" {
                            return Ok(());
                        }
                        let parsed = serde_json::from_str::<GeminiResponse>(data_part).map_err(
                            |_| {
                                LlmError::ProviderError(
                                    "Invalid Gemini stream data. Please try again.".into(),
                                )
                            },
                        )?;
                        if let Some(err) = parsed.error {
                            return Err(LlmError::ProviderError(
                                err.message
                                    .unwrap_or_else(|| "Gemini interrupted the reply.".into()),
                            ));
                        }
                        let (delta_text, chunk_finish) = extract_gemini_text_and_finish(parsed);
                        if let Some(reason) = chunk_finish
                            && !reason.is_empty()
                        {
                            finish_reason = Some(reason);
                        }
                        if !delta_text.is_empty() {
                            accumulated.push_str(&delta_text);
                            let (emotion_opt, completed_bubbles) =
                                extract_completed_bubbles_from_partial_json(&accumulated);
                            let emotion_str = emotion_opt
                                .as_deref()
                                .map(|e| Emotion::from_str_lossy(e).as_str().to_string())
                                .unwrap_or_else(|| "neutral".to_string());
                            while emitted_count < completed_bubbles.len() {
                                let bubble_text = completed_bubbles[emitted_count].trim();
                                if !bubble_text.is_empty() {
                                    on_bubble(StreamedBubbleChunk {
                                        index: emitted_count,
                                        content: bubble_text.to_string(),
                                        emotion: emotion_str.clone(),
                                    });
                                }
                                emitted_count += 1;
                            }
                        }
                        Ok(())
                    };

                    while let Some(chunk) = await_or_cancel(resp.chunk(), cancel.as_deref_mut())
                        .await?
                        .map_err(|err| LlmError::Network(err.to_string()))?
                    {
                        line_buf.extend_from_slice(&chunk);
                        while let Some(newline_pos) = line_buf.iter().position(|&b| b == b'\n') {
                            let mut raw_line: Vec<u8> = line_buf.drain(..=newline_pos).collect();
                            if matches!(raw_line.last(), Some(b'\n')) {
                                raw_line.pop();
                            }
                            if matches!(raw_line.last(), Some(b'\r')) {
                                raw_line.pop();
                            }
                            process_sse_line(&raw_line)?;
                        }
                    }

                    if !line_buf.is_empty() {
                        process_sse_line(&line_buf)?;
                    }

                    eprintln!(
                        "[claudia][gemini] stream completed in {}ms (emitted={})",
                        started.elapsed().as_millis(),
                        emitted_count
                    );

                    if accumulated.trim().is_empty() {
                        return Err(LlmError::ProviderError(
                            "Respons Gemini kosong".to_string(),
                        ));
                    }

                    return resolve_gemini_reply(&accumulated, finish_reason.as_deref());
                }
                Err(err) => {
                    let is_timeout = err.is_timeout();
                    let is_connect = err.is_connect();
                    let sanitized_err = err.without_url();
                    let detail = format_error_chain(&sanitized_err);
                    eprintln!(
                        "[claudia][gemini] stream error (timeout={}, connect={}): {}",
                        is_timeout, is_connect, detail
                    );
                    if !is_timeout && attempt < MAX_RETRIES {
                        await_or_cancel(sleep(backoff_delay(attempt)), cancel.as_deref_mut())
                            .await?;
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
    #[serde(rename = "finishReason")]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiContent {
    parts: Option<Vec<GeminiPart>>,
}

#[derive(Debug, Deserialize)]
struct GeminiPart {
    text: Option<String>,
    #[serde(default)]
    thought: Option<bool>,
}

fn extract_gemini_text_and_finish(parsed: GeminiResponse) -> (String, Option<String>) {
    let Some(candidate) = parsed.candidates.and_then(|mut c| c.drain(..).next()) else {
        return (String::new(), None);
    };
    let finish = candidate.finish_reason;
    let text = candidate
        .content
        .and_then(|c| c.parts)
        .map(|parts| {
            parts
                .into_iter()
                .filter(|p| p.thought != Some(true))
                .filter_map(|p| p.text)
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    (text, finish)
}

fn resolve_gemini_reply(text: &str, finish_reason: Option<&str>) -> Result<ClaudiaReply, LlmError> {
    if let Some(reply) = try_parse_claudia_reply(text) {
        return Ok(reply);
    }
    if finish_reason == Some("MAX_TOKENS") {
        return Err(LlmError::ProviderError(
            "Output Gemini terpotong batas token sebelum JSON selesai. Coba kirim ulang atau perpendek pesan."
                .to_string(),
        ));
    }
    Ok(parse_claudia_reply(text))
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
        self.generate_cancellable(request, None).await
    }

    async fn generate_json_once(&self, request: &LlmRequest, cancel: &mut watch::Receiver<bool>) -> Result<String, LlmError> {
        let payload = self.build_payload(request, GeminiOutputMode::JsonObject);
        self.send_generate_request(payload, Some(cancel), 0).await
    }

    async fn generate_raw_text(&self, request: &LlmRequest) -> Result<String, LlmError> {
        let payload = self.build_payload(request, GeminiOutputMode::PlainText);
        self.send_generate_request(payload, None, MAX_RETRIES).await
    }

    async fn generate_raw_json(&self, request: &LlmRequest) -> Result<String, LlmError> {
        let payload = self.build_payload(request, GeminiOutputMode::JsonObject);
        self.send_generate_request(payload, None, MAX_RETRIES).await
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
            temperature: 0.4,
        }
    }

    #[test]
    fn payload_output_modes_respect_plain_text_vs_json() {
        let provider =
            GeminiProvider::new("test-key".to_string(), "gemini-3.5-flash-lite".to_string())
                .unwrap();

        let plain = provider.build_payload(&sample_request(), GeminiOutputMode::PlainText);
        assert!(plain["generationConfig"].get("responseMimeType").is_none());
        assert!(plain["generationConfig"].get("responseSchema").is_none());

        let raw_json = provider.build_payload(&sample_request(), GeminiOutputMode::JsonObject);
        assert_eq!(
            raw_json["generationConfig"].get("responseMimeType"),
            Some(&json!("application/json"))
        );
        assert!(raw_json["generationConfig"].get("responseSchema").is_none());

        let schema = provider.build_payload(&sample_request(), GeminiOutputMode::ClaudiaSchema);
        assert_eq!(
            schema["generationConfig"].get("responseMimeType"),
            Some(&json!("application/json"))
        );
        assert!(schema["generationConfig"].get("responseSchema").is_some());
    }

    #[test]
    fn thinking_config_is_only_sent_for_gemini_3_and_4_models() {
        let g3 = GeminiProvider::new("k".into(), "gemini-3.5-flash-lite".into()).unwrap();
        assert_eq!(
            g3.build_payload(&sample_request(), GeminiOutputMode::PlainText)["generationConfig"]
                .get("thinkingConfig"),
            Some(&json!({ "thinkingLevel": "LOW" }))
        );

        let g4 = GeminiProvider::new("k".into(), "gemini-4-hydrogen".into()).unwrap();
        assert!(
            g4.build_payload(&sample_request(), GeminiOutputMode::PlainText)["generationConfig"]
                .get("thinkingConfig")
                .is_some()
        );

        let g25 = GeminiProvider::new("k".into(), "gemini-2.5-flash".into()).unwrap();
        assert!(
            g25.build_payload(&sample_request(), GeminiOutputMode::PlainText)["generationConfig"]
                .get("thinkingConfig")
                .is_none()
        );
    }

    #[tokio::test]
    async fn investigation_requests_once_on_rate_limit_timeout_or_stop() {
        super::super::tests::check_single_attempt(
            |url, timeout| {
                let mut provider = GeminiProvider::with_base_url(url, "fixture".into(), "gemini-3.5-flash-lite".into()).unwrap();
                provider.client = Client::builder().timeout(timeout).build().unwrap();
                provider
            },
            |payload| {
            assert_eq!(payload["generationConfig"]["maxOutputTokens"], 1024);
            assert_eq!(payload["generationConfig"]["responseMimeType"], "application/json");
            assert_eq!(payload["contents"][0]["parts"][0]["text"], "Synthetic evidence");
            assert!(payload.get("tools").is_none());
            },
        ).await;
    }

    #[tokio::test]
    async fn streams_sse_bubbles_incrementally_and_skips_thought_parts() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let provider =
            GeminiProvider::with_base_url(url, "test-key".into(), "gemini-3.5-flash-lite".into())
                .unwrap();

        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0; 4096];
            let _ = socket.read(&mut buf).unwrap();
            let c1 = json!({
                "candidates": [{
                    "content": {
                        "parts": [
                            { "text": "internal thought", "thought": true },
                            { "text": "{\"emotion\":\"happy\",\"bubbles\":[\"Hai Anzu!\"," }
                        ]
                    }
                }]
            });
            let c2 = json!({
                "candidates": [{
                    "content": {
                        "parts": [
                            { "text": "\"Lagi ngoding apa?\"],\"sticker\":null,\"tool_request\":null}" }
                        ]
                    },
                    "finishReason": "STOP"
                }]
            });
            let body = format!("data: {c1}\n\ndata: {c2}\n\n");
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });

        let mut streamed = Vec::new();
        let reply = provider
            .generate_with_stream(&sample_request(), None, |chunk| {
                streamed.push((chunk.index, chunk.emotion, chunk.content));
            })
            .await
            .unwrap();

        assert_eq!(reply.emotion, Emotion::Happy);
        assert_eq!(reply.bubbles, vec!["Hai Anzu!", "Lagi ngoding apa?"]);
        assert_eq!(
            streamed,
            vec![
                (0, "happy".to_string(), "Hai Anzu!".to_string()),
                (1, "happy".to_string(), "Lagi ngoding apa?".to_string()),
            ]
        );
        server.join().unwrap();
    }

    #[tokio::test]
    async fn cancels_in_flight_stream_immediately() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let provider =
            GeminiProvider::with_base_url(url, "test-key".into(), "gemini-3.5-flash-lite".into())
                .unwrap();

        let (tx, mut rx) = watch::channel(false);
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0; 4096];
            let _ = socket.read(&mut buf).unwrap();
            let _ = write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n"
            );
            let _ = socket.flush();
            std::thread::sleep(Duration::from_millis(400));
        });

        let cancel_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            tx.send_replace(true);
        });

        let err = provider
            .generate_with_stream(&sample_request(), Some(&mut rx), |_| {})
            .await
            .expect_err("stream should be cancelled");
        assert!(matches!(err, LlmError::Cancelled));

        cancel_task.await.unwrap();
        server.join().unwrap();
    }
}
