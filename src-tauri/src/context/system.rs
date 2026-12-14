use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;

use super::run_cmd_with_timeout;

const SENSORS_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct SystemStatsContext {
    pub ram_used_gib: Option<f64>,
    pub ram_total_gib: Option<f64>,
    pub ram_used_percent: Option<f64>,
    pub cpu_temp_c: Option<f64>,
    pub gpu_temp_c: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemoryStats {
    pub used_gib: f64,
    pub total_gib: f64,
    pub used_percent: f64,
}

pub fn parse_proc_meminfo(raw: &str) -> Option<MemoryStats> {
    let mut mem_total_kb: Option<u64> = None;
    let mut mem_available_kb: Option<u64> = None;
    let mut mem_free_kb: Option<u64> = None;
    let mut buffers_kb: Option<u64> = None;
    let mut cached_kb: Option<u64> = None;

    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(val_str) = parts.next() else {
            continue;
        };
        let Ok(val) = val_str.parse::<u64>() else {
            continue;
        };

        match key {
            "MemTotal:" => mem_total_kb = Some(val),
            "MemAvailable:" => mem_available_kb = Some(val),
            "MemFree:" => mem_free_kb = Some(val),
            "Buffers:" => buffers_kb = Some(val),
            "Cached:" => cached_kb = Some(val),
            _ => {}
        }
    }

    let total_kb = mem_total_kb?;
    if total_kb == 0 {
        return None;
    }

    let available_kb = mem_available_kb
        .unwrap_or_else(|| {
            mem_free_kb.unwrap_or(0) + buffers_kb.unwrap_or(0) + cached_kb.unwrap_or(0)
        })
        .min(total_kb);

    let used_kb = total_kb.saturating_sub(available_kb);
    let kib_per_gib = 1024.0 * 1024.0;
    let total_gib = total_kb as f64 / kib_per_gib;
    let used_gib = used_kb as f64 / kib_per_gib;
    let used_percent = (used_kb as f64 / total_kb as f64) * 100.0;

    Some(MemoryStats {
        used_gib,
        total_gib,
        used_percent,
    })
}

fn find_first_temp_input(value: &Value, preferred_keys: &[&str]) -> Option<f64> {
    let map = value.as_object()?;

    for pref in preferred_keys {
        for (label, inner) in map {
            if label.to_ascii_lowercase().contains(&pref.to_ascii_lowercase()) {
                if let Some(sub) = inner.as_object() {
                    for (field, num) in sub {
                        if field.ends_with("_input") {
                            if let Some(temp) = num.as_f64() {
                                if temp > 0.0 && temp < 150.0 {
                                    return Some(temp);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (_label, inner) in map {
        if let Some(sub) = inner.as_object() {
            for (field, num) in sub {
                if field.starts_with("temp") && field.ends_with("_input") {
                    if let Some(temp) = num.as_f64() {
                        if temp > 0.0 && temp < 150.0 {
                            return Some(temp);
                        }
                    }
                }
            }
        }
    }

    None
}

pub fn parse_sensors_json(raw: &str) -> (Option<f64>, Option<f64>) {
    let Ok(Value::Object(chips)) = serde_json::from_str::<Value>(raw) else {
        return (None, None);
    };

    let mut cpu_temp: Option<f64> = None;
    let mut gpu_temp: Option<f64> = None;

    for (chip_name, chip_val) in &chips {
        let lower = chip_name.to_ascii_lowercase();
        if cpu_temp.is_none()
            && (lower.contains("coretemp")
                || lower.contains("k10temp")
                || lower.contains("zenpower")
                || lower.contains("cpu")
                || lower.contains("acpitz"))
        {
            cpu_temp = find_first_temp_input(
                chip_val,
                &["Package id 0", "Tctl", "Tdie", "CPU", "temp1"],
            );
        }

        if gpu_temp.is_none()
            && (lower.contains("amdgpu")
                || lower.contains("nouveau")
                || lower.contains("nvidia")
                || lower.contains("i915")
                || lower.contains("xe"))
        {
            gpu_temp = find_first_temp_input(chip_val, &["edge", "junction", "temp1"]);
        }
    }

    (cpu_temp, gpu_temp)
}

fn read_sysfs_thermal_fallback() -> Option<f64> {
    let thermal_dir = Path::new("/sys/class/thermal");
    let entries = fs::read_dir(thermal_dir).ok()?;

    let mut fallback_temp: Option<f64> = None;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("thermal_zone") {
            continue;
        }
        let zone_path = entry.path();
        let zone_type = fs::read_to_string(zone_path.join("type"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let raw_temp = match fs::read_to_string(zone_path.join("temp")) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let Ok(milli) = raw_temp.trim().parse::<f64>() else {
            continue;
        };
        let celsius = milli / 1000.0;
        if celsius <= 0.0 || celsius >= 150.0 {
            continue;
        }

        if zone_type.contains("x86_pkg_temp") || zone_type.contains("cpu") {
            return Some(celsius);
        }
        if fallback_temp.is_none() {
            fallback_temp = Some(celsius);
        }
    }

    fallback_temp
}

pub async fn read_system_stats_context() -> Option<SystemStatsContext> {
    let mem = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|raw| parse_proc_meminfo(&raw));

    let (mut cpu_temp, gpu_temp) = match run_cmd_with_timeout("sensors", &["-j"], SENSORS_TIMEOUT).await
    {
        Some(raw_json) => parse_sensors_json(&raw_json),
        None => (None, None),
    };

    if cpu_temp.is_none() {
        cpu_temp = read_sysfs_thermal_fallback();
    }

    if mem.is_none() && cpu_temp.is_none() && gpu_temp.is_none() {
        return None;
    }

    Some(SystemStatsContext {
        ram_used_gib: mem.as_ref().map(|m| m.used_gib),
        ram_total_gib: mem.as_ref().map(|m| m.total_gib),
        ram_used_percent: mem.as_ref().map(|m| m.used_percent),
        cpu_temp_c: cpu_temp,
        gpu_temp_c: gpu_temp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_meminfo_with_mem_available() {
        let raw = "\
MemTotal:       16777216 kB
MemFree:         2097152 kB
MemAvailable:    8388608 kB
Buffers:          524288 kB
Cached:          4194304 kB
";
        let stats = parse_proc_meminfo(raw).expect("should parse meminfo");
        assert!((stats.total_gib - 16.0).abs() < 0.01);
        assert!((stats.used_gib - 8.0).abs() < 0.01);
        assert!((stats.used_percent - 50.0).abs() < 0.01);
    }

    #[test]
    fn parses_proc_meminfo_fallback_without_mem_available() {
        let raw = "\
MemTotal:       8388608 kB
MemFree:        2097152 kB
Buffers:        1048576 kB
Cached:         1048576 kB
";
        let stats = parse_proc_meminfo(raw).expect("should parse fallback meminfo");
        assert!((stats.total_gib - 8.0).abs() < 0.01);
        assert!((stats.used_gib - 4.0).abs() < 0.01);
        assert!((stats.used_percent - 50.0).abs() < 0.01);
    }
}
