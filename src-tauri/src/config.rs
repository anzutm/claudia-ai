use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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
    #[serde(default = "default_true")]
    pub dynamic_tint: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: "claudia-frost".to_string(),
            opacity: 0.50,
            dynamic_tint: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct LegacyProviderConfig {
    pub active: Option<String>,
    pub model: Option<String>,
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

fn default_blocked_apps() -> Vec<String> {
    vec![
        "gparted".to_string(),
        "timeshift".to_string(),
        "passwd".to_string(),
        "pkexec".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionsConfig {
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_allow_read_tools: bool,
    pub allowed_apps: Vec<String>,
    #[serde(default)]
    pub app_aliases: HashMap<String, String>,
    #[serde(default = "default_blocked_apps")]
    pub blocked_apps: Vec<String>,
    pub always_allowed_actions: Vec<String>,
    pub notes_dir: Option<String>,
    pub download_dir: Option<String>,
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
            app_aliases: HashMap::new(),
            blocked_apps: default_blocked_apps(),
            always_allowed_actions: Vec::new(),
            notes_dir: None,
            download_dir: None,
        }
    }
}

impl ActionsConfig {
    pub fn is_always_allowed(&self, action_type: &str) -> bool {
        let needle = action_type.trim().to_ascii_lowercase();
        if matches!(needle.as_str(), "close_app" | "download_youtube") {
            return false;
        }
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
    pub aliases: std::collections::BTreeMap<String, String>,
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
            aliases: std::collections::BTreeMap::new(),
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
    pub local_profile: Option<LocalInferenceProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalInferenceProfile {
    pub model_digest: String,
    pub quantization: String,
    pub ollama_version: String,
    pub context_tokens: usize,
    pub peak_model_vram_mib: u64,
    #[serde(default)]
    pub vision: bool,
}

impl OpenAiCompatConfig {
    pub fn local_context_tokens(&self) -> usize {
        self.local_profile.as_ref().map_or(4096, |profile| profile.context_tokens.clamp(2048, 4096))
    }
}

impl Default for OpenAiCompatConfig {
    fn default() -> Self {
        Self {
            base_url: "http://localhost:11434/v1".to_string(),
            model: "qwen2.5:7b".to_string(),
            local_profile: None,
        }
    }
}

fn default_fullscreen_ignore_classes() -> Vec<String> {
    vec![
        "firefox".to_string(),
        "brave".to_string(),
        "chromium".to_string(),
        "google-chrome".to_string(),
        "zen".to_string(),
        "mpv".to_string(),
        "vlc".to_string(),
        "celluloid".to_string(),
    ]
}

fn default_heavy_processes() -> Vec<String> {
    vec![
        "gamescope".to_string(),
        "wine".to_string(),
        "wineserver".to_string(),
        "proton".to_string(),
        "steam_app_".to_string(),
        "blender".to_string(),
        "ffmpeg".to_string(),
        "obs".to_string(),
        "kdenlive".to_string(),
        "resolve".to_string(),
        "lutris".to_string(),
        "heroic".to_string(),
        "godot".to_string(),
        "unity".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceGuardConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub check_interval_secs: u64,
    pub enter_debounce_secs: u64,
    pub exit_debounce_secs: u64,
    #[serde(default = "default_true")]
    pub detect_fullscreen: bool,
    #[serde(default = "default_fullscreen_ignore_classes")]
    pub fullscreen_ignore_classes: Vec<String>,
    #[serde(default = "default_heavy_processes")]
    pub heavy_processes: Vec<String>,
    #[serde(default = "default_true")]
    pub unload_ollama_vram: bool,
    #[serde(default = "default_true")]
    pub pause_background_llm: bool,
}

impl Default for ResourceGuardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            check_interval_secs: 5,
            enter_debounce_secs: 10,
            exit_debounce_secs: 25,
            detect_fullscreen: true,
            fullscreen_ignore_classes: default_fullscreen_ignore_classes(),
            heavy_processes: default_heavy_processes(),
            unload_ollama_vram: true,
            pause_background_llm: true,
        }
    }
}

fn default_overlay_mode() -> String {
    "pill".to_string()
}

fn default_auto_hide_bubble_secs() -> u64 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_overlay_mode")]
    pub mode: String,
    #[serde(default = "default_auto_hide_bubble_secs")]
    pub auto_hide_bubble_secs: u64,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: default_overlay_mode(),
            auto_hide_bubble_secs: default_auto_hide_bubble_secs(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(from = "RawAppConfig")]
pub struct AppConfig {
    pub window: WindowConfig,
    pub appearance: AppearanceConfig,
    pub llm: LlmConfig,
    pub context: ContextConfig,
    pub proactive: ProactiveConfig,
    pub actions: ActionsConfig,
    pub memory: MemoryConfig,
    pub openai_compat: OpenAiCompatConfig,
    pub resource_guard: ResourceGuardConfig,
    pub overlay: OverlayConfig,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct RawAppConfig {
    pub window: WindowConfig,
    pub appearance: AppearanceConfig,
    pub provider: Option<LegacyProviderConfig>,
    pub llm: Option<LlmConfig>,
    pub context: ContextConfig,
    pub proactive: ProactiveConfig,
    pub actions: ActionsConfig,
    pub memory: MemoryConfig,
    pub openai_compat: OpenAiCompatConfig,
    pub resource_guard: ResourceGuardConfig,
    pub overlay: OverlayConfig,
}

impl From<RawAppConfig> for AppConfig {
    fn from(raw: RawAppConfig) -> Self {
        let llm = match raw.llm {
            Some(llm) => llm,
            None => {
                let mut migrated = LlmConfig::default();
                if let Some(legacy) = raw.provider {
                    if let Some(active) = legacy.active.map(|s| s.trim().to_string())
                        && !active.is_empty()
                    {
                        migrated.provider = active;
                    }
                    if let Some(model) = legacy.model.map(|s| s.trim().to_string())
                        && !model.is_empty()
                    {
                        migrated.model = model;
                    }
                }
                migrated
            }
        };

        Self {
            window: raw.window,
            appearance: raw.appearance,
            llm,
            context: raw.context,
            proactive: raw.proactive,
            actions: raw.actions,
            memory: raw.memory,
            openai_compat: raw.openai_compat,
            resource_guard: raw.resource_guard,
            overlay: raw.overlay,
        }
    }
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
        if normalized.is_empty() || matches!(normalized.as_str(), "close_app" | "download_youtube") {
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

    #[test]
    fn loads_legacy_toml_with_m65_and_m7_defaults() {
        let legacy_toml = r#"
[window]
width = 420
height = 640

[appearance]
theme = "claudia-frost"
opacity = 0.86

[actions]
enabled = true
allowed_apps = ["kitty"]
"#;

        let parsed: AppConfig = toml::from_str(legacy_toml).expect("legacy TOML should parse");
        assert!(parsed.appearance.dynamic_tint);
        assert!(parsed.actions.app_aliases.is_empty());
        assert!(parsed.actions.blocked_apps.iter().any(|a| a == "gparted"));
        assert!(parsed.resource_guard.enabled);
        assert_eq!(parsed.resource_guard.enter_debounce_secs, 10);
        assert_eq!(parsed.resource_guard.exit_debounce_secs, 25);
        assert!(parsed
            .resource_guard
            .fullscreen_ignore_classes
            .iter()
            .any(|c| c == "firefox"));
        assert!(parsed.overlay.enabled);
        assert_eq!(parsed.overlay.mode, "pill");
        assert_eq!(parsed.overlay.auto_hide_bubble_secs, 10);
    }

    #[test]
    fn migrates_legacy_provider_section_and_prefers_llm_when_present() {
        let legacy_only = r#"
[provider]
active = "openai_compat"
model = "gemini-3.5-flash-lite"
"#;
        let migrated: AppConfig = toml::from_str(legacy_only).unwrap();
        assert_eq!(migrated.llm.provider, "openai_compat");
        assert_eq!(migrated.llm.model, "gemini-3.5-flash-lite");

        let serialized = toml::to_string_pretty(&migrated).unwrap();
        assert!(!serialized.contains("[provider]"));

        let both = r#"
[provider]
active = "gemini"
model = "gemini-2.5-flash"

[llm]
provider = "openai_compat"
model = "gemini-4-hydrogen"
"#;
        let modern: AppConfig = toml::from_str(both).unwrap();
        assert_eq!(modern.llm.provider, "openai_compat");
        assert_eq!(modern.llm.model, "gemini-4-hydrogen");
    }
}
