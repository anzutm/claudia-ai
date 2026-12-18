use std::path::PathBuf;

use super::app_index::resolve_desktop_app;
use crate::config::ActionsConfig;
use crate::llm::ToolRequest;

const MAX_CLIPBOARD_WRITE_CHARS: usize = 16_000;
const MAX_NOTE_CONTENT_CHARS: usize = 32_000;
const MAX_FOCUS_DURATION_MINS: u32 = 240;
const MAX_TIMER_DURATION_MINS: u32 = 240;
const MAX_POMODORO_ADD_MINS: u32 = 60;
const MAX_MEDIA_REPEAT_COUNT: u32 = 10;
const MAX_WEB_SEARCH_QUERY_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PomodoroCommand {
    Start,
    Stop,
    Skip,
    Add,
    Status,
    Stopwatch,
}

impl PomodoroCommand {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Start => "Start Pomodoro",
            Self::Stop => "Stop Pomodoro",
            Self::Skip => "Skip Pomodoro Phase",
            Self::Add => "Add Pomodoro Time",
            Self::Status => "Check Lucid Timer Status",
            Self::Stopwatch => "Start Stopwatch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
}

impl MediaCommand {
    pub fn as_playerctl_arg(&self) -> &'static str {
        match self {
            Self::PlayPause => "play-pause",
            Self::Next => "next",
            Self::Previous => "previous",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::PlayPause => "Play / Pause",
            Self::Next => "Next Track",
            Self::Previous => "Previous Track",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedAction {
    OpenUrl {
        url: String,
    },
    MediaControl {
        command: MediaCommand,
        count: u32,
    },
    CopyToClipboard {
        text: String,
    },
    SetFocusMode {
        enabled: bool,
        duration_mins: Option<u32>,
    },
    SetTimer {
        duration_mins: u32,
        label: String,
    },
    PomodoroControl {
        command: PomodoroCommand,
        minutes: Option<u32>,
    },
    ReadClipboard,
    WebSearch {
        query: String,
    },
    CreateNote {
        filename: String,
        content: String,
        notes_dir: PathBuf,
    },
    LaunchApp {
        desktop_id: String,
        display_name: String,
        desktop_path: PathBuf,
        fingerprint: Option<String>,
        exec_basename: String,
    },
    DownloadYoutube(super::download::DownloadRequest),
    CloseApp {
        desktop_id: String,
        display_name: String,
        target: super::launcher::WindowTarget,
    },
}

impl ValidatedAction {
    pub fn action_type(&self) -> &'static str {
        match self {
            Self::OpenUrl { .. } => "open_url",
            Self::MediaControl { .. } => "media_control",
            Self::CopyToClipboard { .. } => "copy_to_clipboard",
            Self::SetFocusMode { .. } => "set_focus_mode",
            Self::SetTimer { .. } => "set_timer",
            Self::PomodoroControl { .. } => "pomodoro_control",
            Self::ReadClipboard => "read_clipboard",
            Self::WebSearch { .. } => "web_search",
            Self::CreateNote { .. } => "create_note",
            Self::LaunchApp { .. } => "launch_app",
            Self::CloseApp { .. } => "close_app",
            Self::DownloadYoutube(_) => "download_youtube",
        }
    }

    pub fn action_label(&self) -> &'static str {
        match self {
            Self::OpenUrl { .. } => "Open URL",
            Self::MediaControl { .. } => "Media Control",
            Self::CopyToClipboard { .. } => "Copy to Clipboard",
            Self::SetFocusMode { .. } => "Focus Mode",
            Self::SetTimer { .. } => "Timer",
            Self::PomodoroControl { .. } => "Lucid Pomodoro",
            Self::ReadClipboard => "Read Clipboard",
            Self::WebSearch { .. } => "Web Search",
            Self::CreateNote { .. } => "Create Note",
            Self::LaunchApp { .. } => "Launch App",
            Self::CloseApp { .. } => "Close App",
            Self::DownloadYoutube(_) => "Download YouTube video",
        }
    }

    pub fn summary_target(&self) -> String {
        match self {
            Self::OpenUrl { url } => url.clone(),
            Self::MediaControl { command, count } => {
                if *count > 1 {
                    format!("{} (×{})", command.label(), count)
                } else {
                    command.label().to_string()
                }
            }
            Self::CopyToClipboard { text } => {
                let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let mut chars = compact.chars();
                let preview: String = chars.by_ref().take(60).collect();
                if chars.next().is_some() {
                    format!("{}… ({} kar)", preview, text.chars().count())
                } else {
                    preview
                }
            }
            Self::SetFocusMode {
                enabled,
                duration_mins,
            } => match (enabled, duration_mins) {
                (true, Some(mins)) => format!("Enable ({}m)", mins),
                (true, None) => "Enable".to_string(),
                (false, _) => "Disable".to_string(),
            },
            Self::SetTimer {
                duration_mins,
                label,
            } => format!("{} ({}m)", label, duration_mins),
            Self::PomodoroControl { command, minutes } => match (command, minutes) {
                (PomodoroCommand::Add, Some(mins)) => format!("{} (+{}m)", command.label(), mins),
                _ => command.label().to_string(),
            },
            Self::DownloadYoutube(request) => request.summary(),
            Self::ReadClipboard => "Read latest text from clipboard".to_string(),
            Self::WebSearch { query } => query.clone(),
            Self::CreateNote { filename, .. } => filename.clone(),
            Self::LaunchApp {
                desktop_id,
                display_name,
                ..
            } => format!("Launch {} ({})", display_name, desktop_id),
            Self::CloseApp {
                desktop_id,
                display_name,
                ..
            } => format!("Close {} ({})", display_name, desktop_id),
        }
    }
}

pub fn resolve_notes_dir(config: &ActionsConfig) -> Result<PathBuf, String> {
    if let Some(custom) = &config.notes_dir {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }

    let base_dir = dirs::data_local_dir()
        .ok_or_else(|| "Unable to determine local data directory".to_string())?;
    Ok(base_dir.join("claudia").join("notes"))
}

pub fn validate_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("URL tidak valid.".to_string());
    }
    if trimmed.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("URL mengandung karakter terlarang.".to_string());
    }

    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(after) = lower.strip_prefix("https://") {
        after
    } else if let Some(after) = lower.strip_prefix("http://") {
        after
    } else {
        return Err("Hanya URL http:// atau https:// yang diizinkan.".to_string());
    };

    let authority = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("Host URL tidak valid.".to_string());
    }

    Ok(trimmed.to_string())
}

pub fn sanitize_note_filename(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Nama file catatan tidak boleh kosong.".to_string());
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err("Nama file catatan tidak boleh mengandung path atau karakter terlarang.".to_string());
    }

    let stem = trimmed
        .strip_suffix(".md")
        .or_else(|| trimmed.strip_suffix(".MD"))
        .unwrap_or(trimmed);

    if stem.is_empty() || stem.len() > 80 {
        return Err("Panjang nama catatan tidak valid.".to_string());
    }

    if !stem
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Nama catatan hanya boleh memakai huruf, angka, '-' atau '_'.".to_string());
    }

    Ok(format!("{}.md", stem))
}

// Use the actual user turn, never the model's reason or quoted context, as authority.
pub(crate) fn app_intent(text: &str) -> Option<(&'static str, String)> {
    let text = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    if text.contains(['?', '\n', ';']) {
        return None;
    }
    let mut words = text.split_whitespace().peekable();
    if matches!(words.peek(), Some(&"claudia" | &"claudia,")) {
        words.next();
    }
    if matches!(words.peek(), Some(&"tolong" | &"please" | &"coba")) {
        words.next();
    }
    let action = match words.next()? {
        "buka" | "bukakan" | "bukain" | "open" | "launch" => "launch_app",
        "tutup" | "tutupkan" | "tutupin" | "close" => "close_app",
        _ => return None,
    };
    if matches!(words.peek(), Some(&"aplikasi" | &"app")) {
        words.next();
    }
    let mut target = words.collect::<Vec<_>>();
    if matches!(target.last(), Some(&"dong" | &"please" | &"ya")) {
        target.pop();
    }
    (!target.is_empty()).then(|| (action, target.join(" ")))
}

pub(crate) fn validate_app_intent(
    req: &ToolRequest,
    text: &str,
    config: &ActionsConfig,
) -> Result<(&'static str, String), String> {
    let action = req.action.trim().to_ascii_lowercase();
    let Some((intent, name)) = app_intent(text) else {
        return Err("Please give a direct open or close command with one app name.".into());
    };
    if !config.enabled
        || intent != action
        || req
            .target
            .as_deref()
            .map(str::trim)
            .is_none_or(|target| target.to_lowercase() != name)
    {
        return Err("I couldn't confirm the requested action and app. No action was taken.".into());
    }
    Ok((intent, name))
}

pub async fn validate_chat_action(
    req: &ToolRequest,
    text: &str,
    config: &ActionsConfig,
    apps: &super::LaunchedApps,
) -> Result<ValidatedAction, String> {
    let action = req.action.trim().to_ascii_lowercase();
    if !matches!(action.as_str(), "launch_app" | "close_app") {
        return validate_tool_request(req, config);
    }
    let (intent, name) = validate_app_intent(req, text, config)?;
    if intent == "launch_app" {
        return validate_tool_request(req, config);
    }
    let entry = resolve_desktop_app(&name, config)?;
    let configured = config
        .app_aliases
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(&name))
        .map_or(name.as_str(), |(_, value)| value.trim());
    if ![
        entry.name.as_str(),
        &entry.desktop_id,
        entry.desktop_id.trim_end_matches(".desktop"),
        &entry.exec_basename,
    ]
    .iter()
    .any(|candidate| candidate.eq_ignore_ascii_case(configured))
    {
        return Err("Please use the exact app name to close a window.".into());
    }
    let target = apps.target(&entry.desktop_id, &entry.exec_basename).await?;
    Ok(ValidatedAction::CloseApp {
        desktop_id: entry.desktop_id,
        display_name: entry.name,
        target,
    })
}

pub fn validate_tool_request(
    req: &ToolRequest,
    config: &ActionsConfig,
) -> Result<ValidatedAction, String> {
    if !config.enabled {
        return Err("Fitur aksi lokal sedang dinonaktifkan di config.".to_string());
    }

    let action = req.action.trim().to_ascii_lowercase();
    if !super::catalog::known_action(&action) {
        return Err("Unknown desktop action. Ask for a supported action or answer without a tool.".into());
    }

    match req.action.trim().to_ascii_lowercase().as_str() {
        "open_url" => {
            let raw_url = req
                .target
                .as_deref()
                .ok_or_else(|| "Target URL kosong.".to_string())?;
            let url = validate_http_url(raw_url)?;
            Ok(ValidatedAction::OpenUrl { url })
        }
        "media_control" => {
            let raw_cmd = req
                .target
                .as_deref()
                .ok_or_else(|| "Perintah media kosong.".to_string())?
                .trim()
                .to_ascii_lowercase();
            let command = match raw_cmd.as_str() {
                "play_pause" | "play-pause" | "playpause" | "pause" | "play" => {
                    MediaCommand::PlayPause
                }
                "next" | "next_track" | "skip" => MediaCommand::Next,
                "previous" | "prev" | "previous_track" | "back" => MediaCommand::Previous,
                _ => {
                    return Err(format!("Perintah media '{}' tidak diizinkan.", raw_cmd));
                }
            };
            let count = match req.value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(raw_count) => {
                    let parsed = raw_count
                        .parse::<u32>()
                        .map_err(|_| "Jumlah pengulangan media tidak valid.".to_string())?;
                    parsed.clamp(1, MAX_MEDIA_REPEAT_COUNT)
                }
                None => 1,
            };
            Ok(ValidatedAction::MediaControl { command, count })
        }
        "copy_to_clipboard" => {
            let raw_text = req
                .value
                .as_deref()
                .or(req.target.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Teks untuk clipboard kosong.".to_string())?;
            let text: String = raw_text.chars().take(MAX_CLIPBOARD_WRITE_CHARS).collect();
            Ok(ValidatedAction::CopyToClipboard { text })
        }
        "set_focus_mode" => {
            let enabled = !matches!(
                req.target
                    .as_deref()
                    .map(str::trim)
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("off") | Some("false") | Some("disable")
            );

            let duration_mins = if enabled {
                req.value
                    .as_deref()
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .map(|m| m.clamp(1, MAX_FOCUS_DURATION_MINS))
            } else {
                None
            };

            Ok(ValidatedAction::SetFocusMode {
                enabled,
                duration_mins,
            })
        }
        "set_timer" => {
            let raw_mins = req
                .value
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Durasi timer (menit) harus diisi.".to_string())?;
            let parsed_mins = raw_mins
                .parse::<u32>()
                .map_err(|_| "Durasi timer harus berupa angka menit.".to_string())?;
            if parsed_mins == 0 {
                return Err("Durasi timer minimal 1 menit.".to_string());
            }
            let duration_mins = parsed_mins.min(MAX_TIMER_DURATION_MINS);
            let label = req
                .target
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(60).collect::<String>())
                .unwrap_or_else(|| format!("Timer {} menit", duration_mins));

            Ok(ValidatedAction::SetTimer {
                duration_mins,
                label,
            })
        }
        "pomodoro_control" => {
            let raw_cmd = req
                .target
                .as_deref()
                .ok_or_else(|| "Perintah pomodoro kosong.".to_string())?
                .trim()
                .to_ascii_lowercase();

            let command = match raw_cmd.as_str() {
                "start" | "begin" | "resume" | "on" => PomodoroCommand::Start,
                "stop" | "end" | "off" | "cancel" | "pause" => PomodoroCommand::Stop,
                "skip" | "next" => PomodoroCommand::Skip,
                "add" | "extend" => PomodoroCommand::Add,
                "status" | "check" => PomodoroCommand::Status,
                "stopwatch" => PomodoroCommand::Stopwatch,
                _ => {
                    return Err(format!("Perintah pomodoro '{}' tidak dikenal.", raw_cmd));
                }
            };

            let minutes = if command == PomodoroCommand::Add {
                let raw_mins = req
                    .value
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Jumlah menit tambahan pomodoro harus diisi.".to_string())?;
                let parsed = raw_mins
                    .parse::<u32>()
                    .map_err(|_| "Jumlah menit tambahan pomodoro tidak valid.".to_string())?;
                if parsed == 0 {
                    return Err("Tambahan waktu pomodoro minimal 1 menit.".to_string());
                }
                Some(parsed.min(MAX_POMODORO_ADD_MINS))
            } else {
                None
            };

            Ok(ValidatedAction::PomodoroControl { command, minutes })
        }
        "read_clipboard" => Ok(ValidatedAction::ReadClipboard),
        "web_search" => {
            let raw_query = req
                .target
                .as_deref()
                .or(req.value.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Query pencarian web tidak boleh kosong.".to_string())?;

            let clean_query: String = raw_query
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_WEB_SEARCH_QUERY_CHARS)
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");

            if clean_query.is_empty() {
                return Err("Query pencarian web tidak valid.".to_string());
            }

            Ok(ValidatedAction::WebSearch { query: clean_query })
        }
        "create_note" => {
            let raw_name = req
                .target
                .as_deref()
                .ok_or_else(|| "Nama file catatan kosong.".to_string())?;
            let filename = sanitize_note_filename(raw_name)?;
            let raw_content = req
                .value
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Isi catatan tidak boleh kosong.".to_string())?;
            let content: String = raw_content.chars().take(MAX_NOTE_CONTENT_CHARS).collect();
            let notes_dir = resolve_notes_dir(config)?;

            Ok(ValidatedAction::CreateNote {
                filename,
                content,
                notes_dir,
            })
        }
        "launch_app" => {
            let raw_app = req
                .target
                .as_deref()
                .ok_or_else(|| "Application name is empty.".to_string())?;
            let resolved = resolve_desktop_app(raw_app, config)?;
            Ok(ValidatedAction::LaunchApp {
                desktop_id: resolved.desktop_id,
                display_name: resolved.name,
                desktop_path: resolved.desktop_path,
                fingerprint: None,
                exec_basename: resolved.exec_basename,
            })
        }
        other => Err(format!("Aksi '{}' tidak dikenal atau tidak diizinkan.", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn app_actions_require_matching_explicit_intent_and_target() {
        let cfg = ActionsConfig::default();
        let apps = super::super::LaunchedApps::default();
        assert_eq!(
            app_intent("Claudia, tolong buka Chrome!"),
            Some(("launch_app", "chrome".into()))
        );
        assert_eq!(
            app_intent("close Chrome"),
            Some(("close_app", "chrome".into()))
        );
        for (action, text) in [
            ("launch_app", "tutup Chrome"),
            ("close_app", "buka Chrome"),
            ("close_app", "jangan tutup Chrome"),
            ("close_app", "tutup Chrome?"),
            ("close_app", "bagaimana cara tutup Chrome"),
            ("launch_app", "open Firefox"),
            ("close_app", "tutup Chrome dan Firefox"),
        ] {
            let req = ToolRequest {
                action: action.into(),
                target: Some("Chrome".into()),
                value: None,
                reason: String::new(),
            };
            assert!(validate_chat_action(&req, text, &cfg, &apps).await.is_err());
        }
    }

    #[test]
    fn validates_launch_app_blocks_paths_and_blocked_apps() {
        let cfg = ActionsConfig::default();
        let path_req = ToolRequest {
            action: "launch_app".to_string(),
            target: Some("/usr/bin/kitty".to_string()),
            value: None,
            reason: "test".to_string(),
        };
        assert!(validate_tool_request(&path_req, &cfg).is_err());

        let blocked_req = ToolRequest {
            action: "launch_app".to_string(),
            target: Some("gparted".to_string()),
            value: None,
            reason: "test".to_string(),
        };
        assert!(validate_tool_request(&blocked_req, &cfg).is_err());

        let action = ValidatedAction::LaunchApp {
            desktop_id: "code.desktop".to_string(),
            display_name: "Visual Studio Code".to_string(),
            desktop_path: PathBuf::from("/usr/share/applications/code.desktop"),
            fingerprint: None,
            exec_basename: "code".to_string(),
        };
        assert_eq!(
            action.summary_target(),
            "Launch Visual Studio Code (code.desktop)"
        );
    }

    #[test]
    fn validates_pomodoro_stopwatch_and_pause_alias() {
        let cfg = ActionsConfig::default();

        let sw_req = ToolRequest {
            action: "pomodoro_control".to_string(),
            target: Some("stopwatch".to_string()),
            value: None,
            reason: "test".to_string(),
        };
        assert_eq!(
            validate_tool_request(&sw_req, &cfg),
            Ok(ValidatedAction::PomodoroControl {
                command: PomodoroCommand::Stopwatch,
                minutes: None,
            })
        );

        let pause_req = ToolRequest {
            action: "pomodoro_control".to_string(),
            target: Some("pause".to_string()),
            value: None,
            reason: "test".to_string(),
        };
        assert_eq!(
            validate_tool_request(&pause_req, &cfg),
            Ok(ValidatedAction::PomodoroControl {
                command: PomodoroCommand::Stop,
                minutes: None,
            })
        );
    }

    #[test]
    fn blocks_path_traversal_in_create_note_filename() {
        assert_eq!(sanitize_note_filename("ide_proyek"), Ok("ide_proyek.md".to_string()));
        assert_eq!(sanitize_note_filename("catatan-m3.md"), Ok("catatan-m3.md".to_string()));

        assert!(sanitize_note_filename("../evil.md").is_err());
        assert!(sanitize_note_filename("/etc/passwd").is_err());
        assert!(sanitize_note_filename("sub/note.md").is_err());
        assert!(sanitize_note_filename("..\\evil.md").is_err());
        assert!(sanitize_note_filename("bad name.md").is_err());
    }

    #[test]
    fn validates_only_http_and_https_urls() {
        assert_eq!(
            validate_http_url("https://github.com/tauri-apps/tauri"),
            Ok("https://github.com/tauri-apps/tauri".to_string())
        );
        assert_eq!(
            validate_http_url("http://localhost:1420"),
            Ok("http://localhost:1420".to_string())
        );

        assert!(validate_http_url("file:///etc/passwd").is_err());
        assert!(validate_http_url("javascript:alert(1)").is_err());
        assert!(validate_http_url("https://").is_err());
        assert!(validate_http_url("https://example.com && ls").is_err());
    }

    #[test]
    fn validates_media_control_and_rejects_unknown_actions() {
        let cfg = ActionsConfig::default();

        let valid_media = ToolRequest {
            action: "media_control".to_string(),
            target: Some("next".to_string()),
            value: None,
            reason: "Skip track".to_string(),
        };
        assert!(matches!(
            validate_tool_request(&valid_media, &cfg),
            Ok(ValidatedAction::MediaControl {
                command: MediaCommand::Next,
                count: 1
            })
        ));

        let repeat_media = ToolRequest {
            action: "media_control".to_string(),
            target: Some("next".to_string()),
            value: Some("2".to_string()),
            reason: "Skip 2 tracks".to_string(),
        };
        assert!(matches!(
            validate_tool_request(&repeat_media, &cfg),
            Ok(ValidatedAction::MediaControl {
                command: MediaCommand::Next,
                count: 2
            })
        ));

        let valid_timer = ToolRequest {
            action: "set_timer".to_string(),
            target: Some("Masak mie".to_string()),
            value: Some("5".to_string()),
            reason: "Pasang timer 5 menit".to_string(),
        };
        assert!(matches!(
            validate_tool_request(&valid_timer, &cfg),
            Ok(ValidatedAction::SetTimer { duration_mins: 5, .. })
        ));

        let zero_timer = ToolRequest {
            action: "set_timer".to_string(),
            target: None,
            value: Some("0".to_string()),
            reason: "Invalid".to_string(),
        };
        assert!(validate_tool_request(&zero_timer, &cfg).is_err());

        let bad_media = ToolRequest {
            action: "media_control".to_string(),
            target: Some("stop_all".to_string()),
            value: None,
            reason: "Invalid".to_string(),
        };
        assert!(validate_tool_request(&bad_media, &cfg).is_err());

        let shell_attempt = ToolRequest {
            action: "run_shell".to_string(),
            target: Some("ls".to_string()),
            value: None,
            reason: "Arbitrary".to_string(),
        };
        assert!(validate_tool_request(&shell_attempt, &cfg).is_err());

        let pomo_start = ToolRequest {
            action: "pomodoro_control".to_string(),
            target: Some("start".to_string()),
            value: None,
            reason: "Mulai sesi pomodoro".to_string(),
        };
        assert!(matches!(
            validate_tool_request(&pomo_start, &cfg),
            Ok(ValidatedAction::PomodoroControl {
                command: PomodoroCommand::Start,
                minutes: None
            })
        ));

        let pomo_add_missing = ToolRequest {
            action: "pomodoro_control".to_string(),
            target: Some("add".to_string()),
            value: None,
            reason: "Tambah waktu".to_string(),
        };
        assert!(validate_tool_request(&pomo_add_missing, &cfg).is_err());

        let read_clip = ToolRequest {
            action: "read_clipboard".to_string(),
            target: None,
            value: None,
            reason: "Baca error di clipboard".to_string(),
        };
        assert!(matches!(
            validate_tool_request(&read_clip, &cfg),
            Ok(ValidatedAction::ReadClipboard)
        ));

        let web_ok = ToolRequest {
            action: "web_search".to_string(),
            target: Some("hyprland\nlatest release".to_string()),
            value: None,
            reason: "Cari info rilis terbaru".to_string(),
        };
        assert_eq!(
            validate_tool_request(&web_ok, &cfg),
            Ok(ValidatedAction::WebSearch {
                query: "hyprlandlatest release".to_string()
            })
        );

        let web_empty = ToolRequest {
            action: "web_search".to_string(),
            target: Some("   ".to_string()),
            value: None,
            reason: "Kosong".to_string(),
        };
        assert!(validate_tool_request(&web_empty, &cfg).is_err());
    }
}
