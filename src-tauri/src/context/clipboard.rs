use serde::Serialize;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const CLIPBOARD_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Serialize)]
pub struct ClipboardPayload {
    pub text: String,
    pub char_count: usize,
    pub truncated: bool,
}

pub fn truncate_chars(raw: &str, max_chars: usize) -> ClipboardPayload {
    let limit = max_chars.max(1);
    let mut chars = raw.chars();
    let collected: String = chars.by_ref().take(limit).collect();
    let truncated = chars.next().is_some();
    let char_count = collected.chars().count();

    ClipboardPayload {
        text: collected,
        char_count,
        truncated,
    }
}

pub async fn read_wl_clipboard(max_chars: usize) -> Result<ClipboardPayload, String> {
    let mut cmd = Command::new("wl-paste");
    cmd.args(["--no-newline"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(CLIPBOARD_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "Pembacaan clipboard melebihi batas waktu.".to_string())?
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                "Tool `wl-paste` (wl-clipboard) tidak ditemukan di sistem.".to_string()
            } else {
                format!("Gagal menjalankan `wl-paste`: {}", err)
            }
        })?;

    if !output.status.success() {
        return Err("Clipboard sedang kosong atau tidak berisi teks.".to_string());
    }

    let raw_text = String::from_utf8_lossy(&output.stdout).into_owned();
    if raw_text.trim().is_empty() {
        return Err("Clipboard sedang kosong.".to_string());
    }

    Ok(truncate_chars(&raw_text, max_chars))
}
