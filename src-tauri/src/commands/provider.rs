use serde::{Deserialize, Serialize};
use tauri::State;

use crate::actions::validator::validate_http_url;
use crate::config::ConfigState;
use crate::llm::ollama_manager::{is_local_ollama_url, LocalOllamaModel, OllamaProcessManager};
use crate::secrets::{
    clear_openai_api_key, get_api_key_status_info, get_openai_api_key_status_info,
    save_openai_api_key, ApiKeyStatus,
};

#[derive(Debug, Clone, Serialize)]
pub struct ProviderSettingsPayload {
    pub active_provider: String,
    pub gemini_model: String,
    pub openai_base_url: String,
    pub openai_model: String,
    pub gemini_key_status: ApiKeyStatus,
    pub openai_key_status: ApiKeyStatus,
    pub active_model_display: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProviderRequest {
    pub active_provider: String,
    pub gemini_model: String,
    pub openai_base_url: String,
    pub openai_model: String,
    pub openai_api_key: Option<String>,
    pub clear_openai_key: Option<bool>,
}

pub(crate) fn build_provider_payload(
    cfg: &crate::config::AppConfig,
) -> Result<ProviderSettingsPayload, String> {
    let active_provider = cfg.llm.provider.clone();
    let active_model_display = if active_provider == "openai_compat" {
        format!("ollama · {}", cfg.openai_compat.model)
    } else {
        cfg.llm.model.clone()
    };

    Ok(ProviderSettingsPayload {
        active_provider,
        gemini_model: cfg.llm.model.clone(),
        openai_base_url: cfg.openai_compat.base_url.clone(),
        openai_model: cfg.openai_compat.model.clone(),
        gemini_key_status: get_api_key_status_info()?,
        openai_key_status: get_openai_api_key_status_info()?,
        active_model_display,
    })
}

#[tauri::command]
pub fn get_provider_settings(
    config_state: State<'_, ConfigState>,
) -> Result<ProviderSettingsPayload, String> {
    let cfg = config_state.snapshot()?;
    build_provider_payload(&cfg)
}

#[tauri::command]
pub async fn list_local_ollama_models(
    ollama_manager: State<'_, OllamaProcessManager>,
) -> Result<Vec<LocalOllamaModel>, String> {
    ollama_manager.list_local_models().await
}

#[tauri::command]
pub async fn update_provider_settings(
    skills: State<'_, super::skills::Reviews>,
    payload: UpdateProviderRequest,
    config_state: State<'_, ConfigState>,
    ollama_manager: State<'_, OllamaProcessManager>,
) -> Result<ProviderSettingsPayload, String> {
    let _turn = super::chat::CHAT_TURN.lock().await;
    let provider = payload.active_provider.trim().to_ascii_lowercase();
    if provider != "gemini" && provider != "openai_compat" {
        return Err(format!("Unknown provider '{}'.", provider));
    }

    let gemini_model = payload.gemini_model.trim().to_string();
    if provider == "gemini" && gemini_model.is_empty() {
        return Err("Gemini model name cannot be empty.".to_string());
    }

    let openai_base_url = validate_http_url(&payload.openai_base_url)?;
    let openai_model = payload.openai_model.trim().to_string();
    if provider == "openai_compat" && openai_model.is_empty() {
        return Err("OpenAI-compatible model name cannot be empty.".to_string());
    }

    if payload.clear_openai_key.unwrap_or(false) {
        let _ = clear_openai_api_key()?;
    } else if let Some(raw_key) = payload.openai_api_key.as_deref() {
        let trimmed = raw_key.trim();
        if !trimmed.is_empty() {
            let _ = save_openai_api_key(trimmed)?;
        }
    }

    let updated = config_state.update_and_save(|cfg| {
        cfg.llm.provider = provider.clone();

        if !gemini_model.is_empty() {
            cfg.llm.model = gemini_model.clone();
        }
        if cfg.openai_compat.base_url != openai_base_url {
            cfg.openai_compat.local_profile = None;
            cfg.openai_compat.base_url = openai_base_url.clone();
        }
        if !openai_model.is_empty() && cfg.openai_compat.model != openai_model {
            cfg.openai_compat.local_profile = None;
            cfg.openai_compat.model = openai_model.clone();
        }
        Ok(())
    })?;

    skills.clear()?;
    if provider == "openai_compat" && is_local_ollama_url(&openai_base_url) {
        ollama_manager.ensure_running(&openai_base_url, updated.openai_compat.local_context_tokens()).await?;
    } else {
        ollama_manager.stop().await;
    }

    build_provider_payload(&updated)
}
