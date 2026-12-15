use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use serde::Serialize;
use std::io::Cursor;
use std::process::Stdio;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::process::Command;
use tokio::time::sleep;

const SLURP_TIMEOUT: Duration = Duration::from_secs(30);
const GRIM_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_SCREENSHOT_WIDTH: u32 = 1280;
const JPEG_QUALITY: u8 = 82;

#[derive(Debug, Clone, Serialize)]
pub struct ScreenshotCapture {
    pub data_base64: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: usize,
}

struct RestoreWindowGuard {
    app: AppHandle,
    should_restore: bool,
}

impl RestoreWindowGuard {
    fn new(app: AppHandle, should_restore: bool) -> Self {
        Self {
            app,
            should_restore,
        }
    }
}

impl Drop for RestoreWindowGuard {
    fn drop(&mut self) {
        if !self.should_restore {
            return;
        }
        if let Some(window) = self.app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
}

async fn select_region_geometry() -> Result<Option<String>, String> {
    let mut cmd = Command::new("slurp");
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(SLURP_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "Pemilihan area screenshot melebihi batas waktu.".to_string())?
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                "Tool `slurp` tidak ditemukan di sistem.".to_string()
            } else {
                format!("Gagal menjalankan `slurp`: {}", err)
            }
        })?;

    if !output.status.success() {
        // Esc / user cancellation exits non-zero; treat cleanly as cancelled.
        return Ok(None);
    }

    let geom = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if geom.is_empty() {
        Ok(None)
    } else {
        Ok(Some(geom))
    }
}

async fn run_grim_png(geometry: Option<&str>) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("grim");
    if let Some(region) = geometry {
        cmd.args(["-g", region, "-"]);
    } else {
        cmd.arg("-");
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(GRIM_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "Capture screenshot dengan `grim` melebihi batas waktu.".to_string())?
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                "Tool `grim` tidak ditemukan di sistem.".to_string()
            } else {
                format!("Gagal menjalankan `grim`: {}", err)
            }
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Gagal menangkap layar dengan `grim`.".to_string()
        } else {
            format!("Gagal menangkap layar: {}", stderr)
        });
    }

    if output.stdout.is_empty() {
        return Err("Output screenshot `grim` kosong.".to_string());
    }

    Ok(output.stdout)
}

fn compress_png_to_jpeg(raw_png: &[u8]) -> Result<ScreenshotCapture, String> {
    let decoded = image::load_from_memory(raw_png)
        .map_err(|err| format!("Gagal memproses gambar screenshot: {}", err))?;

    let resized = if decoded.width() > MAX_SCREENSHOT_WIDTH {
        let new_height =
            ((decoded.height() as u64 * MAX_SCREENSHOT_WIDTH as u64) / decoded.width() as u64).max(1) as u32;
        decoded.resize(MAX_SCREENSHOT_WIDTH, new_height, FilterType::Triangle)
    } else {
        decoded
    };

    let width = resized.width();
    let height = resized.height();
    let rgb = resized.to_rgb8();

    let mut jpeg_bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_bytes), JPEG_QUALITY);
    encoder
        .encode_image(&rgb)
        .map_err(|err| format!("Gagal mengompresi screenshot ke JPEG: {}", err))?;

    let size_bytes = jpeg_bytes.len();
    let data_base64 = BASE64_STANDARD.encode(&jpeg_bytes);

    Ok(ScreenshotCapture {
        data_base64,
        mime_type: "image/jpeg".to_string(),
        width,
        height,
        size_bytes,
    })
}

pub async fn capture_wayland_screenshot(
    mode: &str,
    app: &AppHandle,
) -> Result<Option<ScreenshotCapture>, String> {
    if mode != "region" && mode != "screen" {
        return Err(format!("Mode screenshot tidak dikenal: '{}'", mode));
    }

    let was_visible = app
        .get_webview_window("main")
        .and_then(|win| win.is_visible().ok())
        .unwrap_or(false);

    if was_visible {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        sleep(Duration::from_millis(200)).await;
    }

    let _restore_guard = RestoreWindowGuard::new(app.clone(), was_visible);

    let geometry = if mode == "region" {
        match select_region_geometry().await? {
            Some(g) => Some(g),
            None => return Ok(None),
        }
    } else {
        None
    };

    let raw_png = run_grim_png(geometry.as_deref()).await?;
    let capture = tauri::async_runtime::spawn_blocking(move || compress_png_to_jpeg(&raw_png))
        .await
        .map_err(|err| format!("Gagal memproses gambar screenshot di worker: {}", err))??;
    Ok(Some(capture))
}
