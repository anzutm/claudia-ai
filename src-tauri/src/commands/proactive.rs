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

    let detail = match trigger {
        TriggerKind::HighThermalOrRam => {
            "Simulasi uji coba: suhu CPU terdeteksi 88°C dan pemakaian RAM 91%.".to_string()
        }
        TriggerKind::LateNightCare => {
            "Simulasi uji coba: sudah larut malam dan Anzu masih aktif di depan layar.".to_string()
        }
        TriggerKind::GentleCheckin => {
            "Simulasi uji coba: sudah cukup lama sejak obrolan terakhir.".to_string()
        }
    };

    dispatch_proactive_trigger(&app, trigger, detail).await
}
