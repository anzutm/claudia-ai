use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub width: u32,
    pub height: u32,
    pub always_on_top: bool,
    pub start_hidden: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 420,
            height: 640,
            always_on_top: true,
            start_hidden: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: String,
    pub opacity: f64,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: "claudia-frost".to_string(),
            opacity: 0.86,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfig {
    pub active: String,
    pub model: String,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            active: "gemini".to_string(),
            model: "gemini-2.5-flash".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub window: WindowConfig,
    pub appearance: AppearanceConfig,
    pub provider: ProviderConfig,
}

pub struct ConfigState {
    pub config: AppConfig,
    pub path: PathBuf,
}

pub fn resolve_config_path() -> Result<PathBuf, String> {
    let base_dir = dirs::config_dir()
        .ok_or_else(|| "Unable to determine user config directory".to_string())?;
    Ok(base_dir.join("claudia").join("config.toml"))
}

pub fn load_or_create_config() -> Result<(AppConfig, PathBuf), String> {
    let config_path = resolve_config_path()?;

    if !config_path.exists() {
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Failed to create config directory '{}': {}",
                    parent.display(),
                    err
                )
            })?;
        }

        let default_config = AppConfig::default();
        let serialized = toml::to_string_pretty(&default_config)
            .map_err(|err| format!("Failed to serialize default config: {}", err))?;

        fs::write(&config_path, serialized).map_err(|err| {
            format!(
                "Failed to write default config '{}': {}",
                config_path.display(),
                err
            )
        })?;

        return Ok((default_config, config_path));
    }

    let raw = fs::read_to_string(&config_path).map_err(|err| {
        format!(
            "Failed to read config file '{}': {}",
            config_path.display(),
            err
        )
    })?;

    let parsed: AppConfig = toml::from_str(&raw).map_err(|err| {
        format!(
            "Failed to parse config file '{}': {}",
            config_path.display(),
            err
        )
    })?;

    Ok((parsed, config_path))
}

#[tauri::command]
pub fn get_config(state: State<'_, ConfigState>) -> AppConfig {
    state.config.clone()
}

#[tauri::command]
pub fn get_config_path(state: State<'_, ConfigState>) -> String {
    state.path.to_string_lossy().into_owned()
}
