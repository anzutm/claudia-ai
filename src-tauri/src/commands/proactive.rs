use tauri::AppHandle;

use crate::proactive::rules::TriggerKind;
use crate::proactive::{dispatch_proactive_trigger, ProactiveMessageEvent};

#[tauri::command]
pub async fn trigger_proactive_test(
    kind: String,
    app: AppHandle,
) -> Result<ProactiveMessageEvent, String> {
    let trigger = TriggerKind::from_str(&kind).ok_or_else(|| {
        format!(
            "Jenis pemicu '{}' tidak dikenal. Gunakan: high_thermal_or_ram, late_night_care, atau gentle_checkin.",
            kind
        )
    })?;

    dispatch_proactive_trigger(&app, trigger).await
}
