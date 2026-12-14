use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    pub provider: String,
    pub model: String,
    pub temperature: f32,
    pub max_history_messages: usize,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: "gemini".to_string(),
            model: "gemini-3.8-flash".to_string(),
            temperature: 0.75,
            max_history_messages: 24,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextConfig {
    pub enabled: bool,
    pub include_mpris: bool,
    pub include_active_window: bool,
    pub include_system_stats: bool,
    pub blocked_window_keywords: Vec<String>,
    pub max_clipboard_chars: usize,
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            include_mpris: true,
            include_active_window: true,
            include_system_stats: true,
            blocked_window_keywords: vec![
                "incognito".to_string(),
                "private".to_string(),
                "password".to_string(),
                "keepass".to_string(),
                "bitwarden".to_string(),
                "wallet".to_string(),
                "vault".to_string(),
            ],
            max_clipboard_chars: 2000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProactiveConfig {
    pub enabled: bool,
    pub poll_interval_secs: u64,
    pub global_cooldown_mins: u64,
    pub cpu_temp_threshold_c: f32,
    pub ram_percent_threshold: f32,
    pub late_night_start_hour: u8,
    pub late_night_end_hour: u8,
    pub pause_on_fullscreen: bool,
    pub desktop_notifications: bool,
}

impl Default for ProactiveConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval_secs: 60,
            global_cooldown_mins: 45,
            cpu_temp_threshold_c: 86.0,
            ram_percent_threshold: 90.0,
            late_night_start_hour: 23,
            late_night_end_hour: 4,
            pause_on_fullscreen: true,
            desktop_notifications: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionsConfig {
    pub enabled: bool,
    pub allowed_apps: Vec<String>,
    pub always_allowed_actions: Vec<String>,
    pub notes_dir: Option<String>,
}

impl Default for ActionsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            allowed_apps: vec![
                "brave".to_string(),
                "firefox".to_string(),
                "kitty".to_string(),
                "alacritty".to_string(),
            ],
            always_allowed_actions: Vec::new(),
            notes_dir: None,
        }
    }
}

impl ActionsConfig {
    pub fn is_always_allowed(&self, action_type: &str) -> bool {
        let needle = action_type.trim().to_ascii_lowercase();
        self.always_allowed_actions
            .iter()
            .any(|item| item.trim().eq_ignore_ascii_case(&needle))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub window: WindowConfig,
    pub appearance: AppearanceConfig,
    pub provider: ProviderConfig,
    pub llm: LlmConfig,
    pub context: ContextConfig,
    pub proactive: ProactiveConfig,
    pub actions: ActionsConfig,
}

pub struct ConfigState {
    pub config: RwLock<AppConfig>,
    pub path: PathBuf,
}

impl ConfigState {
    pub fn new(config: AppConfig, path: PathBuf) -> Self {
        Self {
            config: RwLock::new(config),
            path,
        }
    }

    pub fn snapshot(&self) -> Result<AppConfig, String> {
        self.config
            .read()
            .map(|guard| guard.clone())
            .map_err(|_| "Config state lock poisoned".to_string())
    }

    pub fn add_always_allowed_action(&self, action_type: &str) -> Result<(), String> {
        let normalized = action_type.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return Ok(());
        }

        let mut guard = self
            .config
            .write()
            .map_err(|_| "Config state lock poisoned".to_string())?;

        if !guard.actions.is_always_allowed(&normalized) {
            guard.actions.always_allowed_actions.push(normalized);
            let serialized = toml::to_string_pretty(&*guard)
                .map_err(|err| format!("Failed to serialize config: {}", err))?;
            fs::write(&self.path, serialized).map_err(|err| {
                format!(
                    "Failed to save config '{}': {}",
                    self.path.display(),
                    err
                )
            })?;
        }

        Ok(())
    }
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
pub fn get_config(state: State<'_, ConfigState>) -> Result<AppConfig, String> {
    state.snapshot()
}

#[tauri::command]
pub fn get_config_path(state: State<'_, ConfigState>) -> String {
    state.path.to_string_lossy().into_owned()
}
