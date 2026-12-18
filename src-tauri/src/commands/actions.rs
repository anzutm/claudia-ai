use tauri::{AppHandle, Manager, State};

use crate::actions::{
    ApprovalContext, build_live_card_hint, execute_validated_action, run_direct_media_action,
    run_direct_timer_action, ActionExecutionResult, DirectControlStatus, PendingActionStore,
};
use crate::config::ConfigState;
use crate::actions::{download::{DownloadQuality, DownloadSnapshot, Downloads}, validator::ValidatedAction};

#[tauri::command]
pub async fn confirm_local_action(
    action_id: String,
    always_allow: Option<bool>,
    download_quality: Option<DownloadQuality>,
    store: State<'_, PendingActionStore>,
    config_state: State<'_, ConfigState>,
    downloads: State<'_, Downloads>,
    app: AppHandle,
) -> Result<ActionExecutionResult, String> {
    let _turn = super::chat::CHAT_TURN.lock().await;
    let config = config_state.snapshot()?;
    let context = {
        let db = app.state::<crate::db::DbState>();
        let conn = db.0.lock().map_err(|_| "Chat database unavailable.")?;
        ApprovalContext::capture(&crate::db::queries::get_active_session(&conn)?.id, &config)
    };
    let validated = store.take_valid(action_id.trim(), &context, &config.actions)?;

    if let ValidatedAction::DownloadYoutube(request) = validated {
        if always_allow == Some(true) {
            return Err("Video downloads require one-time confirmation.".into());
        }
        let job_id = downloads.start(request, &config.actions, app, download_quality.unwrap_or_default())?;
        return Ok(ActionExecutionResult {
            action_id, status: "queued".into(), message: "Download queued.".into(),
            live_card_hint: None, download_job_id: Some(job_id),
        });
    }

    let close = validated.action_type() == "close_app";
    if close && !config_state.snapshot()?.actions.enabled {
        return Err("Local actions are disabled.".into());
    }
    if always_allow.unwrap_or(false) && !close {
        config_state.add_always_allowed_action(validated.action_type())?;
    }

    let hint = build_live_card_hint(&validated);
    match execute_validated_action(validated, &app).await {
        Ok(message) => Ok(ActionExecutionResult {
            action_id,
            status: if close { "requested" } else { "executed" }.to_string(),
            message,
            live_card_hint: hint,
            download_job_id: None,
        }),
        Err(message) => Ok(ActionExecutionResult {
            action_id,
            status: "failed".to_string(),
            message,
            live_card_hint: None,
            download_job_id: None,
        }),
    }
}

#[tauri::command]
pub fn reject_local_action(
    turns: State<'_, super::read_turn::ReadTurns>,
    action_id: String,
    store: State<'_, PendingActionStore>,
) -> Result<ActionExecutionResult, String> {
    turns.take(action_id.trim());
    let _ = store.remove(action_id.trim())?;
    Ok(ActionExecutionResult {
        action_id,
        status: "rejected".to_string(),
        message: "Action cancelled by user.".to_string(),
        live_card_hint: None,
        download_job_id: None,
    })
}

#[tauri::command]
pub async fn run_direct_media_control(command: String) -> Result<DirectControlStatus, String> {
    run_direct_media_action(&command).await
}

#[tauri::command]
pub async fn run_direct_timer_control(
    command: String,
    app: AppHandle,
) -> Result<DirectControlStatus, String> {
    run_direct_timer_action(&command, &app).await
}


#[tauri::command]
pub fn list_downloads(downloads: State<'_, Downloads>) -> Result<Vec<DownloadSnapshot>, String> {
    downloads.list()
}

#[tauri::command]
pub fn cancel_download(id: String, downloads: State<'_, Downloads>) -> Result<(), String> {
    downloads.cancel(&id)
}

#[tauri::command]
pub fn dismiss_download(id: String, downloads: State<'_, Downloads>) -> Result<(), String> {
    downloads.dismiss(&id)
}

#[tauri::command]
pub async fn show_download_folder(id: String, downloads: State<'_, Downloads>) -> Result<(), String> {
    let folder = downloads.saved_folder(&id)?;
    let mut command = tokio::process::Command::new("xdg-open");
    command.arg(folder).kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match tokio::time::timeout(std::time::Duration::from_secs(5), command.status()).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        _ => Err("Could not open the download folder.".into()),
    }
}
