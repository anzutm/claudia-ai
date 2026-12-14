use std::path::PathBuf;

use crate::config::ActionsConfig;
use crate::llm::ToolRequest;

const MAX_CLIPBOARD_WRITE_CHARS: usize = 16_000;
const MAX_NOTE_CONTENT_CHARS: usize = 32_000;
const MAX_FOCUS_DURATION_MINS: u32 = 240;
const MAX_TIMER_DURATION_MINS: u32 = 240;
const MAX_MEDIA_REPEAT_COUNT: u32 = 10;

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
            Self::Next => "Track Berikutnya",
            Self::Previous => "Track Sebelumnya",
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
    CreateNote {
        filename: String,
        content: String,
        notes_dir: PathBuf,
    },
    LaunchApp {
        executable: String,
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
            Self::CreateNote { .. } => "create_note",
            Self::LaunchApp { .. } => "launch_app",
        }
    }

    pub fn action_label(&self) -> &'static str {
        match self {
            Self::OpenUrl { .. } => "Buka Tautan",
            Self::MediaControl { .. } => "Kontrol Media",
            Self::CopyToClipboard { .. } => "Salin ke Clipboard",
            Self::SetFocusMode { .. } => "Mode Fokus",
            Self::SetTimer { .. } => "Timer",
            Self::CreateNote { .. } => "Buat Catatan",
            Self::LaunchApp { .. } => "Buka Aplikasi",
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
                (true, Some(mins)) => format!("Aktifkan ({} menit)", mins),
                (true, None) => "Aktifkan".to_string(),
                (false, _) => "Nonaktifkan".to_string(),
            },
            Self::SetTimer {
                duration_mins,
                label,
            } => format!("{} ({} menit)", label, duration_mins),
            Self::CreateNote { filename, .. } => filename.clone(),
            Self::LaunchApp { executable } => executable.clone(),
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

pub fn validate_allowed_app(raw: &str, allowed_apps: &[String]) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Nama aplikasi tidak valid.".to_string());
    }

    let matched = allowed_apps
        .iter()
        .find(|allowed| allowed.trim() == trimmed)
        .ok_or_else(|| format!("Aplikasi '{}' tidak ada dalam allowlist.", trimmed))?;

    Ok(matched.trim().to_string())
}

pub fn validate_tool_request(
    req: &ToolRequest,
    config: &ActionsConfig,
) -> Result<ValidatedAction, String> {
    if !config.enabled {
        return Err("Fitur aksi lokal sedang dinonaktifkan di config.".to_string());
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
            let enabled = match req
                .target
                .as_deref()
                .map(str::trim)
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("off") | Some("false") | Some("disable") => false,
                _ => true,
            };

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
                .ok_or_else(|| "Nama aplikasi kosong.".to_string())?;
            let executable = validate_allowed_app(raw_app, &config.allowed_apps)?;
            Ok(ValidatedAction::LaunchApp { executable })
        }
        other => Err(format!("Aksi '{}' tidak dikenal atau tidak diizinkan.", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_launch_app_against_strict_allowlist() {
        let allowed = vec!["kitty".to_string(), "firefox".to_string()];

        assert_eq!(
            validate_allowed_app("kitty", &allowed),
            Ok("kitty".to_string())
        );
        assert!(validate_allowed_app("bash", &allowed).is_err());
        assert!(validate_allowed_app("/usr/bin/kitty", &allowed).is_err());
        assert!(validate_allowed_app("kitty --hold", &allowed).is_err());
        assert!(validate_allowed_app("kitty; rm -rf /", &allowed).is_err());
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
    }
}
