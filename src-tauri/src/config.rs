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

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionsConfig {
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_allow_read_tools: bool,
    pub allowed_apps: Vec<String>,
    pub always_allowed_actions: Vec<String>,
    pub notes_dir: Option<String>,
}

impl Default for ActionsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_allow_read_tools: true,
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

fn default_summarize_every_n() -> usize {
    18
}

fn default_max_summary_chars() -> usize {
    1200
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryConfig {
    pub enabled: bool,
    pub extract_every_n_user_messages: usize,
    pub max_injected_memories: usize,
    #[serde(default = "default_true")]
    pub enable_rolling_summary: bool,
    #[serde(default = "default_summarize_every_n")]
    pub summarize_every_n_overflow_messages: usize,
    #[serde(default = "default_max_summary_chars")]
    pub max_summary_chars: usize,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            extract_every_n_user_messages: 6,
            max_injected_memories: 10,
            enable_rolling_summary: true,
            summarize_every_n_overflow_messages: 18,
            max_summary_chars: 1200,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenAiCompatConfig {
    pub base_url: String,
    pub model: String,
}

impl Default for OpenAiCompatConfig {
    fn default() -> Self {
        Self {
            base_url: "http://localhost:11434/v1".to_string(),
            model: "qwen2.5:7b".to_string(),
        }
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
    pub memory: MemoryConfig,
    pub openai_compat: OpenAiCompatConfig,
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

    pub fn update_and_save<F>(&self, mutator: F) -> Result<AppConfig, String>
    where
        F: FnOnce(&mut AppConfig) -> Result<(), String>,
    {
        let mut guard = self
            .config
            .write()
            .map_err(|_| "Config state lock poisoned".to_string())?;

        let mut next = guard.clone();
        mutator(&mut next)?;

        let serialized = toml::to_string_pretty(&next)
            .map_err(|err| format!("Failed to serialize config: {}", err))?;

        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Failed to create config directory '{}': {}",
                    parent.display(),
                    err
                )
            })?;
        }

        fs::write(&self.path, serialized).map_err(|err| {
            format!(
                "Failed to save config '{}': {}",
                self.path.display(),
                err
            )
        })?;

        *guard = next.clone();
        Ok(next)
    }

    pub fn add_always_allowed_action(&self, action_type: &str) -> Result<(), String> {
        let normalized = action_type.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return Ok(());
        }

        let already_allowed = self.snapshot()?.actions.is_always_allowed(&normalized);
        if already_allowed {
            return Ok(());
        }

        self.update_and_save(|cfg| {
            if !cfg.actions.is_always_allowed(&normalized) {
                cfg.actions.always_allowed_actions.push(normalized);
            }
            Ok(())
        })?;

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

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn updating_provider_preserves_other_config_sections() {
        let temp_dir = std::env::temp_dir().join(format!("claudia-cfg-test-{}", Uuid::new_v4()));
        let cfg_path = temp_dir.join("config.toml");

        let mut initial = AppConfig::default();
        initial.window.width = 1366;
        initial.proactive.cpu_temp_threshold_c = 82.5;
        initial.actions.always_allowed_actions = vec!["media_control".to_string()];
        initial.memory.max_injected_memories = 12;

        let state = ConfigState::new(initial, cfg_path.clone());
        let updated = state
            .update_and_save(|cfg| {
                cfg.llm.provider = "openai_compat".to_string();
                cfg.provider.active = "openai_compat".to_string();
                cfg.openai_compat.base_url = "http://127.0.0.1:11434/v1".to_string();
                cfg.openai_compat.model = "qwen2.5:14b".to_string();
                Ok(())
            })
            .expect("should update and save config");

        assert_eq!(updated.llm.provider, "openai_compat");
        assert_eq!(updated.openai_compat.model, "qwen2.5:14b");
        assert_eq!(updated.window.width, 1366);
        assert!((updated.proactive.cpu_temp_threshold_c - 82.5).abs() < f32::EPSILON);
        assert_eq!(
            updated.actions.always_allowed_actions,
            vec!["media_control".to_string()]
        );
        assert_eq!(updated.memory.max_injected_memories, 12);

        let raw = fs::read_to_string(&cfg_path).expect("saved config file should exist");
        let reparsed: AppConfig = toml::from_str(&raw).expect("reparsed config should be valid");
        assert_eq!(reparsed.window.width, 1366);
        assert_eq!(reparsed.openai_compat.model, "qwen2.5:14b");
        assert_eq!(reparsed.memory.max_injected_memories, 12);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
