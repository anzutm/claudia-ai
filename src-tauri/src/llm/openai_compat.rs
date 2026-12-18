use async_trait::async_trait;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as StdError;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::time::sleep;

use super::ollama_manager::{MODEL_ACTIVITY, is_local_ollama_url};
use super::{
    await_or_cancel, extract_completed_bubbles_from_partial_json, parse_claudia_reply,
    shared_llm_client, try_parse_claudia_reply, ClaudiaReply, Emotion, LlmError, LlmProvider,
    LlmRequest, MessageRole, StreamedBubbleChunk,
};

const MAX_RETRIES: usize = 2;
const DEFAULT_MAX_TOKENS: u32 = 1024;

// Allow modest runtime overhead above 2 GiB without spending desktop headroom.
const MAX_MODEL_VRAM_MIB: u64 = 2176;
const DESKTOP_HEADROOM_MIB: u64 = 512;

fn fits_local_vram(total: u64, used: u64, resident: u64, model_peak: u64) -> bool {
    (1..=MAX_MODEL_VRAM_MIB).contains(&model_peak)
        && resident <= model_peak
        && used.saturating_sub(resident)
            .saturating_add(model_peak)
            .saturating_add(DESKTOP_HEADROOM_MIB) <= total.min(4096)
}

pub(crate) fn local_reply_budget(context_tokens: usize) -> usize {
    if context_tokens < 3072 { 512 } else { 1024 }
}

#[derive(Clone, Copy)]
enum OpenAiOutputMode {
    ClaudiaSchema,
    JsonObject,
    PlainText,
}

pub struct OpenAiCompatibleProvider {
    client: Client,
    base_url: String,
    model: String,
    api_key: Option<String>,
    local_profile: Option<crate::config::LocalInferenceProfile>,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        base_url: String,
        model: String,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        let client = shared_llm_client()?;

        Ok(Self {
            client,
            base_url,
            model,
            api_key,
            local_profile: None,
        })
    }

    pub fn with_local_profile(mut self, profile: Option<crate::config::LocalInferenceProfile>) -> Self {
        self.local_profile = profile;
        self
    }

    async fn admit_local_request(&self, payload: &Value) -> Result<(), LlmError> {
        if !is_local_ollama_url(&self.base_url) {
            return Ok(());
        }
        let error = |reason: &str| LlmError::ProviderError(format!(
            "Local model '{}' cannot run: {reason} Review its measured 4 GB profile or choose a model in Settings.",
            self.model,
        ));
        let profile = self.local_profile.as_ref().ok_or_else(|| error("no measured profile."))?;
        if !(2048..=4096).contains(&profile.context_tokens)
            || !(1..=MAX_MODEL_VRAM_MIB).contains(&profile.peak_model_vram_mib)
        {
            return Err(error("the profile must use 2K–4K context and at most 2,176 MiB of model VRAM."));
        }
        if !profile.vision && payload["messages"].as_array().is_some_and(|messages| {
            messages.iter().any(|message| message["content"].is_array())
        }) {
            return Err(error("this profile does not qualify for images."));
        }
        let fetch = |path: &'static str| async move {
            self.client.get(format!("http://127.0.0.1:11434/api/{path}"))
                .timeout(Duration::from_secs(1)).send().await?
                .error_for_status()?.json::<Value>().await
        };
        let (version, tags, running) = tokio::try_join!(fetch("version"), fetch("tags"), fetch("ps"))
            .map_err(|_| error("cannot read Ollama version, model inventory or residency."))?;
        let normalized_name = |name: &str| {
            if name.rsplit('/').next().is_some_and(|last| last.contains(':')) {
                name.to_owned()
            } else {
                format!("{name}:latest")
            }
        };
        if version["version"].as_str() != Some(profile.ollama_version.as_str())
            || !tags["models"].as_array().is_some_and(|models| models.iter().any(|model| {
                model["name"].as_str().is_some_and(|name| normalized_name(name) == normalized_name(&self.model))
                    && model["digest"].as_str() == Some(profile.model_digest.as_str())
                    && model["details"]["quantization_level"].as_str() == Some(profile.quantization.as_str())
            }))
        {
            return Err(error("model digest, quantization, or Ollama version changed."));
        }
        let running = running["models"].as_array().ok_or_else(|| error("Ollama residency is unknown."))?;
        let mut selected_resident_mib = 0;
        for entry in running {
            if entry["digest"].as_str() != Some(profile.model_digest.as_str()) {
                return Err(error("another model is loaded on the Ollama server."));
            }
            if entry["context_length"].as_u64() != Some(profile.context_tokens as u64) {
                return Err(error("running context differs from the measured profile."));
            }
            selected_resident_mib = entry["size_vram"].as_u64()
                .ok_or_else(|| error("Ollama VRAM usage is unknown."))? / (1024 * 1024);
            if selected_resident_mib > profile.peak_model_vram_mib {
                return Err(error("model residency exceeds the measured peak."));
            }
        }
        let mut cmd = tokio::process::Command::new("nvidia-smi");
        cmd.args(["--query-gpu=memory.total,memory.used,temperature.gpu", "--format=csv,noheader,nounits"])
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(1), cmd.output()).await
            .map_err(|_| error("VRAM telemetry timed out."))?
            .map_err(|_| error("VRAM telemetry is unavailable."))?;
        let memory = String::from_utf8_lossy(&output.stdout);
        let mut rows = memory.lines();
        let (total, used, temperature) = rows.next().and_then(|row| {
            let mut values = row.split(',').map(str::trim);
            Some((
                values.next()?.parse::<u64>().ok()?,
                values.next()?.parse::<u64>().ok()?,
                values.next()?.parse::<f64>().ok()?,
            ))
        }).filter(|_| output.status.success() && rows.next().is_none())
          .ok_or_else(|| error("VRAM and temperature telemetry requires a single reporting GPU."))?;
        if !temperature.is_finite() || temperature >= 85.0 {
            return Err(error("the GPU is too hot to start a request."));
        }
        if !fits_local_vram(total, used, selected_resident_mib, profile.peak_model_vram_mib) {
            return Err(error("insufficient VRAM headroom for the selected profile."));
        }
        Ok(())
    }

    fn build_payload(&self, request: &LlmRequest, stream: bool, mode: OpenAiOutputMode) -> Value {
        let structured_qwen_chat = matches!(mode, OpenAiOutputMode::ClaudiaSchema)
            && is_local_ollama_url(&self.base_url)
            && self.model.trim().eq_ignore_ascii_case("qwen2.5:3b");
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
            if let Some(extra) = &msg.extra_context
                && !extra.trim().is_empty()
            {
                text = format!("{}\n\n{}", extra.trim(), text);
            }

            // Prior assistant replies should model the same format as the next
            // reply. History stores only the visible text of each bubble.
            if structured_qwen_chat && matches!(msg.role, MessageRole::Assistant) {
                text = json!({
                    "emotion": "neutral",
                    "bubbles": [text],
                    "sticker": null,
                    "tool_request": null
                }).to_string();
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
            "stream": stream
        });

        if is_local_ollama_url(&self.base_url)
            && let Some(obj) = payload.as_object_mut()
        {
            obj.insert("reasoning_effort".to_string(), json!("none"));
            let context = self.local_profile.as_ref().map_or(4096, |profile| profile.context_tokens);
            let output = if matches!(mode, OpenAiOutputMode::ClaudiaSchema) {
                local_reply_budget(context)
            } else { 512 };
            obj.insert("max_tokens".into(), json!(output));
            let format = if structured_qwen_chat {
                Some(json!({
                        "type": "json_schema",
                        "json_schema": {
                            "name": "claudia_reply",
                            "strict": true,
                            "schema": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["emotion", "bubbles", "sticker", "tool_request"],
                                "properties": {
                                    "emotion": {"enum": ["neutral", "happy", "thinking", "smug", "worried", "annoyed"]},
                                    "bubbles": {"type": "array", "minItems": 1, "items": {"type": "string", "minLength": 1}},
                                    "sticker": {"enum": [null, "none", "cheer", "smug", "shy", "sleepy", "thinking", "pat"]},
                                    "tool_request": crate::actions::catalog::schema(
                                        request.system_prompt.contains(crate::actions::catalog::TOOL_SECTION),
                                        request.system_prompt.contains("- launch_app:") && !request.system_prompt.contains("- web_search:"),
                                    )
                                }
                            }
                        }
                    }))
            } else if matches!(mode, OpenAiOutputMode::ClaudiaSchema | OpenAiOutputMode::JsonObject) {
                Some(json!({ "type": "json_object" }))
            } else {
                None
            };
            if let Some(fmt) = format {
                obj.insert("response_format".into(), fmt);
            }
        }

        payload
    }

    fn check_local_budget(&self, payload: &Value) -> Result<(), LlmError> {
        if !is_local_ollama_url(&self.base_url) {
            return Ok(());
        }
        fn content_cost(content: &Value) -> usize {
            if let Some(text) = content.as_str() {
                return text.len().div_ceil(3);
            }
            content.as_array().map_or(0, |parts| parts.iter().map(|part| {
                if part["type"] == "image_url" { 1024 } else { content_cost(&part["text"]) }
            }).sum())
        }
        let input = payload["messages"].as_array().map_or(0, |messages| {
            messages.iter().map(|message| 12 + content_cost(&message["content"])).sum::<usize>()
        });
        let output = payload["max_tokens"].as_u64().unwrap_or(u64::from(DEFAULT_MAX_TOKENS)) as usize;
        if input + output + 128 > self.local_profile.as_ref().map_or(4096, |profile| profile.context_tokens) {
            return Err(LlmError::ProviderError(
                "The local context budget is full. Shorten the message, quote, or attachment and try again.".into(),
            ));
        }
        Ok(())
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
        let _activity = if is_local_ollama_url(&self.base_url) {
            Some(await_or_cancel(MODEL_ACTIVITY.lock(), cancel.as_deref_mut()).await?)
        } else {
            None
        };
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
        let payload = self.build_payload(request, true, OpenAiOutputMode::ClaudiaSchema);
        self.check_local_budget(&payload)?;
        await_or_cancel(self.admit_local_request(&payload), cancel.as_deref_mut()).await??;

        for attempt in 0..=MAX_RETRIES {
            let started = Instant::now();
            eprintln!(
                "[claudia][openai_compat] streaming request to '{}' (model '{}', attempt {}/{})",
                endpoint,
                self.model.trim(),
                attempt + 1,
                MAX_RETRIES + 1
            );

            let mut req_builder = self.client.post(&endpoint).json(&payload);
            if let Some(key) = &self.api_key
                && !key.trim().is_empty()
            {
                req_builder = req_builder.bearer_auth(key.trim());
            }

            match await_or_cancel(req_builder.send(), cancel.as_deref_mut()).await? {
                Ok(mut resp) => {
                    let status = resp.status();
                    if !status.is_success() {
                        eprintln!(
                            "[claudia][openai_compat] stream HTTP {} in {}ms",
                            status.as_u16(),
                            started.elapsed().as_millis()
                        );
                        let body = await_or_cancel(resp.text(), cancel.as_deref_mut())
                            .await?
                            .unwrap_or_default();
                        let err = map_http_error(status, &body);
                        let is_retryable =
                            matches!(err, LlmError::RateLimited | LlmError::ServiceUnavailable);
                        if is_retryable && attempt < MAX_RETRIES {
                            await_or_cancel(
                                sleep(Duration::from_millis(800 * (attempt as u64 + 1))),
                                cancel.as_deref_mut(),
                            )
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
                        let parsed: ChatCompletionResponse =
                            await_or_cancel(resp.json(), cancel.as_deref_mut())
                                .await?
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
                        return resolve_completion_reply(&text, finish_reason.as_deref());
                    }

                    let mut line_buf: Vec<u8> = Vec::new();
                    let mut accumulated = String::new();
                    let mut finish_reason: Option<String> = None;
                    let mut emitted_count = 0usize;
                    let mut stream_done = false;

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

                            let line = String::from_utf8_lossy(&raw_line);
                            let trimmed = line.trim();
                            if trimmed.is_empty() || !trimmed.starts_with("data:") {
                                continue;
                            }
                            let data_part = trimmed["data:".len()..].trim();
                            if data_part == "[DONE]" {
                                stream_done = true;
                                break;
                            }

                            let chunk_json =
                                serde_json::from_str::<ChatCompletionStreamChunk>(data_part)
                                    .map_err(|_| {
                                        LlmError::ProviderError(
                                            "Invalid stream data. Please try again.".into(),
                                        )
                                    })?;
                            if chunk_json.error.is_some() {
                                return Err(LlmError::ProviderError(
                                    "The provider interrupted the reply.".into(),
                                ));
                            }
                            if let Some(choice) =
                                chunk_json.choices.and_then(|mut c| c.drain(..).next())
                            {
                                if let Some(reason) = choice.finish_reason
                                    && !reason.is_empty()
                                {
                                    finish_reason = Some(reason);
                                }
                                if let Some(delta_text) = choice.delta.and_then(|d| d.content) {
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
                            }
                        }

                        if stream_done {
                            break;
                        }
                    }

                    if !stream_done && finish_reason.is_none() {
                        return Err(LlmError::ProviderError(
                            "The reply was interrupted. Please try again.".into(),
                        ));
                    }
                    eprintln!(
                        "[claudia][openai_compat] stream completed in {}ms (emitted={})",
                        started.elapsed().as_millis(),
                        emitted_count
                    );

                    if accumulated.trim().is_empty() {
                        return Err(LlmError::ProviderError(
                            "Respons provider kosong".to_string(),
                        ));
                    }

                    return resolve_completion_reply(&accumulated, finish_reason.as_deref());
                }
                Err(err) => {
                    let is_timeout = err.is_timeout();
                    let is_connect = err.is_connect();
                    let sanitized = err.without_url();
                    let detail = format_error_chain(&sanitized);
                    eprintln!(
                        "[claudia][openai_compat] stream error (timeout={}, connect={}): {}",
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
                        await_or_cancel(sleep(Duration::from_millis(800)), cancel.as_deref_mut())
                            .await?;
                        continue;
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
        let output = self
            .request_completion(request, OpenAiOutputMode::ClaudiaSchema, cancel, MAX_RETRIES)
            .await?;
        resolve_completion_reply(&output.text, output.finish_reason.as_deref())
    }

    async fn request_completion(
        &self,
        request: &LlmRequest,
        mode: OpenAiOutputMode,
        mut cancel: Option<&mut watch::Receiver<bool>>,
        retries: usize,
    ) -> Result<RawCompletionOutput, LlmError> {
        let _activity = if is_local_ollama_url(&self.base_url) {
            Some(await_or_cancel(MODEL_ACTIVITY.lock(), cancel.as_deref_mut()).await?)
        } else {
            None
        };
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
        let payload = self.build_payload(request, false, mode);
        self.check_local_budget(&payload)?;
        await_or_cancel(self.admit_local_request(&payload), cancel.as_deref_mut()).await??;

        for attempt in 0..=retries {
            let started = Instant::now();
            eprintln!(
                "[claudia][openai_compat] sending request to '{}' (model '{}', attempt {}/{})",
                endpoint,
                self.model.trim(),
                attempt + 1,
                retries + 1
            );

            let mut req_builder = self.client.post(&endpoint).json(&payload);
            if let Some(key) = &self.api_key
                && !key.trim().is_empty()
            {
                req_builder = req_builder.bearer_auth(key.trim());
            }

            match await_or_cancel(req_builder.send(), cancel.as_deref_mut()).await? {
                Ok(resp) => {
                    let status = resp.status();
                    eprintln!(
                        "[claudia][openai_compat] received HTTP {} in {}ms",
                        status.as_u16(),
                        started.elapsed().as_millis()
                    );

                    if status.is_success() {
                        let parsed: ChatCompletionResponse =
                            await_or_cancel(resp.json(), cancel.as_deref_mut())
                                .await?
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

                    let body = await_or_cancel(resp.text(), cancel.as_deref_mut())
                        .await?
                        .unwrap_or_default();
                    let err = map_http_error(status, &body);
                    let is_retryable =
                        matches!(err, LlmError::RateLimited | LlmError::ServiceUnavailable);
                    if is_retryable && attempt < retries {
                        await_or_cancel(
                            sleep(Duration::from_millis(800 * (attempt as u64 + 1))),
                            cancel.as_deref_mut(),
                        )
                        .await?;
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
                    if attempt < retries {
                        await_or_cancel(sleep(Duration::from_millis(800)), cancel.as_deref_mut())
                            .await?;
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

#[derive(Debug, Deserialize)]
struct ChatCompletionStreamChunk {
    error: Option<Value>,
    choices: Option<Vec<ChatCompletionStreamChoice>>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionStreamChoice {
    delta: Option<ChatCompletionDelta>,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionDelta {
    content: Option<String>,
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
        self.generate_cancellable(request, None).await
    }

    async fn generate_json_once(&self, request: &LlmRequest, cancel: &mut watch::Receiver<bool>) -> Result<String, LlmError> {
        let output = self.request_completion(request, OpenAiOutputMode::JsonObject, Some(cancel), 0).await?;
        if output.finish_reason.as_deref() != Some("stop") {
            return Err(LlmError::ProviderError("Ollama did not finish the investigation response.".into()));
        }
        Ok(output.text)
    }

    async fn generate_raw_text(&self, request: &LlmRequest) -> Result<String, LlmError> {
        let output = self
            .request_completion(request, OpenAiOutputMode::PlainText, None, MAX_RETRIES)
            .await?;
        Ok(output.text)
    }

    async fn generate_raw_json(&self, request: &LlmRequest) -> Result<String, LlmError> {
        let output = self
            .request_completion(request, OpenAiOutputMode::JsonObject, None, MAX_RETRIES)
            .await?;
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
    fn local_vram_admission_enforces_model_budget_and_desktop_headroom() {
        assert!(fits_local_vram(4096, 42, 0, 2127));
        assert!(fits_local_vram(4096, 2137, 1998, 2127));
        assert!(!fits_local_vram(4096, 42, 0, 2177));
        assert!(!fits_local_vram(4096, 1458, 0, 2127));
        assert!(!fits_local_vram(4096, 2168, 2128, 2127));
        assert!(!fits_local_vram(2500, 42, 0, 2127));
    }

    #[tokio::test]
    async fn investigation_cannot_load_an_unqualified_local_model() {
        let provider = OpenAiCompatibleProvider::new(
            "http://127.0.0.1:11434/v1".into(), "fixture".into(), None,
        ).unwrap();
        let (_stop, mut cancel) = watch::channel(false);
        let result = provider.generate_json_once(&sample_request(), &mut cancel).await;
        assert!(matches!(result, Err(LlmError::ProviderError(message)) if message.contains("no measured profile")));
    }

    #[tokio::test]
    async fn investigation_requests_once_on_rate_limit_timeout_or_stop() {
        super::super::tests::check_single_attempt(
            |url, timeout| {
                let mut provider = OpenAiCompatibleProvider::new(url, "fixture".into(), None).unwrap();
                provider.client = Client::builder().timeout(timeout).build().unwrap();
                provider
            },
            |payload| {
            assert_eq!(payload["stream"], false);
            assert_eq!(payload["messages"][1]["content"], "Synthetic evidence");
            assert!(payload.get("tools").is_none());
            },
        ).await;
    }

    #[tokio::test]
    async fn local_unqualified_model_cannot_open_an_inference_request() {
        let provider = OpenAiCompatibleProvider::new(
            "http://127.0.0.1:11434/v1".into(), "manual:3b".into(), None,
        ).unwrap();
        let error = provider.generate(&sample_request()).await.unwrap_err();
        assert!(error.to_user_message().contains("no measured profile"));
    }

    #[test]
    fn final_budget_rejects_an_oversize_attachment_even_on_a_different_local_model() {
        let provider = OpenAiCompatibleProvider::new(
            "http://127.0.0.1:11434/v1".into(), "manual:3b".into(), None,
        ).unwrap();
        let mut request = sample_request();
        request.messages[0].extra_context = Some("large clipboard ".repeat(1500));
        let payload = provider.build_payload(&request, true, OpenAiOutputMode::ClaudiaSchema);
        assert!(provider.check_local_budget(&payload).is_err());
    }

    #[tokio::test]
    async fn interrupted_stream_cannot_commit_a_tool_and_next_turn_recovers() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let provider = OpenAiCompatibleProvider::new(url, "test".into(), None).unwrap();
        let server = std::thread::spawn(move || {
            let content =
                json!({"bubbles":["Hi"],"tool_request":{"action":"launch_app","target":"Demo"}});
            let chunk = json!({"choices":[{"delta":{"content":content.to_string()}}]});
            for end in ["", "data: broken\n\n", "data: [DONE]\n\n"] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0; 4096];
                let _ = socket.read(&mut buf).unwrap();
                let body = format!("data: {chunk}\n\n{end}");
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        for _ in 0..2 {
            assert!(
                provider
                    .generate_with_stream(&sample_request(), None, |_| {})
                    .await
                    .is_err()
            );
        }
        let reply = provider
            .generate_with_stream(&sample_request(), None, |_| {})
            .await
            .unwrap();
        assert_eq!(reply.bubbles, ["Hi"]);
        server.join().unwrap();
    }

    #[tokio::test]
    async fn cancels_in_flight_stream_immediately() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let provider = OpenAiCompatibleProvider::new(url, "test".into(), None).unwrap();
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
            .expect_err("stream should cancel");
        assert!(matches!(err, LlmError::Cancelled));
        cancel_task.await.unwrap();
        server.join().unwrap();
    }

    #[test]
    fn includes_reasoning_effort_none_and_max_tokens_for_local_ollama() {
        let provider = OpenAiCompatibleProvider::new(
            "http://localhost:11434/v1".to_string(),
            "qwen3.5:4b".to_string(),
            None,
        )
        .expect("provider should build");
        let payload = provider.build_payload(&sample_request(), false, OpenAiOutputMode::ClaudiaSchema);
        assert_eq!(payload.get("reasoning_effort"), Some(&json!("none")));
        assert_eq!(
            payload.get("response_format"),
            Some(&json!({ "type": "json_object" }))
        );
        assert_eq!(payload.get("max_tokens"), Some(&json!(1024)));
    }

    #[test]
    fn qwen_chat_requires_bubbles_without_changing_raw_generation() {
        let provider = OpenAiCompatibleProvider::new(
            "http://localhost:11434/v1".into(), "qwen2.5:3b".into(), None,
        ).unwrap();
        for stream in [false, true] {
            let payload = provider.build_payload(&sample_request(), stream, OpenAiOutputMode::ClaudiaSchema);
            let schema = &payload["response_format"]["json_schema"]["schema"];
            assert_eq!(schema["properties"]["bubbles"]["minItems"], 1);
            assert!(schema["required"].as_array().unwrap().contains(&json!("bubbles")));
        }
        let mut request = sample_request();
        let mut prior = request.messages[0].clone();
        prior.role = MessageRole::Assistant;
        prior.content = "Hei!".into();
        request.messages.insert(0, prior);
        let chat = provider.build_payload(&request, false, OpenAiOutputMode::ClaudiaSchema);
        let replayed: Value = serde_json::from_str(chat["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(replayed["bubbles"], json!(["Hei!"]));
        let raw_json = provider.build_payload(&request, false, OpenAiOutputMode::JsonObject);
        assert_eq!(raw_json["messages"][1]["content"], "Hei!");
        assert_eq!(raw_json["response_format"], json!({"type": "json_object"}));
        let raw_text = provider.build_payload(&request, false, OpenAiOutputMode::PlainText);
        assert_eq!(raw_text["messages"][1]["content"], "Hei!");
        assert!(raw_text.get("response_format").is_none());
    }

    #[test]
    fn omits_reasoning_effort_field_for_remote_endpoint() {
        let provider = OpenAiCompatibleProvider::new(
            "https://api.openai.com/v1".to_string(),
            "gpt-4o-mini".to_string(),
            None,
        )
        .expect("provider should build");
        let payload = provider.build_payload(&sample_request(), false, OpenAiOutputMode::ClaudiaSchema);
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

    #[test]
    fn extracts_completed_bubbles_from_partial_json_stream() {
        let partial_1 = r#"{"emotion":"happy","bubbles":["Hai Anzu~","Lagi ng"#;
        let (emo_1, b_1) = extract_completed_bubbles_from_partial_json(partial_1);
        assert_eq!(emo_1.as_deref(), Some("happy"));
        assert_eq!(b_1, vec!["Hai Anzu~"]);

        let partial_2 = r#"{"emotion":"smug","bubbles":["Halo \"Anzu\"!","Cek [1] dan {2}"],"sticker":null"#;
        let (emo_2, b_2) = extract_completed_bubbles_from_partial_json(partial_2);
        assert_eq!(emo_2.as_deref(), Some("smug"));
        assert_eq!(b_2, vec!["Halo \"Anzu\"!", "Cek [1] dan {2}"]);
    }
}
