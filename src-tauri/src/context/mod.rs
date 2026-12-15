pub mod clipboard;
pub mod mpris;
pub mod screenshot;
pub mod system;
pub mod window;

use serde::Serialize;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::RwLock;

use crate::config::ContextConfig;
use mpris::MprisContext;
use system::SystemStatsContext;
use window::ActiveWindowContext;

const CONTEXT_CACHE_TTL: Duration = Duration::from_secs(6);
const LIVE_PROBE_TIMEOUT: Duration = Duration::from_millis(150);

fn clip_live_field(raw: &str, max_chars: usize) -> String {
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", head)
    } else {
        head
    }
}

pub fn format_live_media_timer_line(
    mpris_raw: Option<&str>,
    timer_raw: Option<&str>,
) -> Option<String> {
    let mut parts = Vec::new();

    if let Some(raw) = mpris_raw {
        let cols: Vec<&str> = raw.trim().splitn(3, "||").collect();
        if cols.len() == 3 && cols[0].trim().eq_ignore_ascii_case("playing") {
            let artist = cols[1].trim();
            let title = cols[2].trim();
            if !title.is_empty() {
                let short_title = clip_live_field(title, 44);
                if artist.is_empty() {
                    parts.push(format!("Playing \"{}\"", short_title));
                } else {
                    parts.push(format!(
                        "Playing \"{}\" by {}",
                        short_title,
                        clip_live_field(artist, 22)
                    ));
                }
            }
        }
    }

    if let Some(raw_timer) = timer_raw {
        let trimmed = raw_timer.trim();
        let lower = trimmed.to_ascii_lowercase();
        if !trimmed.is_empty() && lower != "idle" && !lower.starts_with("idle") {
            parts.push(format!("Lucid Timer: {}", clip_live_field(trimmed, 24)));
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(format!("[Live: {}]", parts.join(" | ")))
    }
}

pub async fn read_live_media_and_timer_line(include_mpris: bool) -> Option<String> {
    let (mpris_raw, timer_raw) = tokio::join!(
        async {
            if !include_mpris {
                return None;
            }
            run_cmd_with_timeout(
                "playerctl",
                &["metadata", "--format", "{{status}}||{{artist}}||{{title}}"],
                LIVE_PROBE_TIMEOUT,
            ).await
        },
        run_cmd_with_timeout("qs", &["ipc", "call", "timer", "status"], LIVE_PROBE_TIMEOUT),
    );
    format_live_media_timer_line(mpris_raw.as_deref(), timer_raw.as_deref())
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LinuxContextSnapshot {
    pub mpris: Option<MprisContext>,
    pub active_window: Option<ActiveWindowContext>,
    pub system: Option<SystemStatsContext>,
}

#[derive(Default)]
pub struct AmbientContextCache {
    cached: RwLock<Option<(Instant, LinuxContextSnapshot)>>,
}

impl AmbientContextCache {
    pub async fn get_or_collect(
        &self,
        config: &ContextConfig,
        force_refresh: bool,
    ) -> LinuxContextSnapshot {
        if !config.enabled {
            return LinuxContextSnapshot::default();
        }

        if !force_refresh {
            let guard = self.cached.read().await;
            if let Some((captured_at, snapshot)) = guard.as_ref() {
                if captured_at.elapsed() < CONTEXT_CACHE_TTL {
                    let mut visible = snapshot.clone();
                    if !config.include_mpris {
                        visible.mpris = None;
                    }
                    if !config.include_active_window {
                        visible.active_window = None;
                    }
                    if !config.include_system_stats {
                        visible.system = None;
                    }
                    return visible;
                }
            }
        }

        let fresh = collect_ambient_context(config).await;
        let mut guard = self.cached.write().await;
        *guard = Some((Instant::now(), fresh.clone()));
        fresh
    }
}

pub async fn run_cmd_with_timeout(
    program: &str,
    args: &[&str],
    timeout_dur: Duration,
) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let output = tokio::time::timeout(timeout_dur, cmd.output())
        .await
        .ok()?
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Some(text)
}

pub async fn collect_ambient_with_fullscreen(
    config: &ContextConfig,
) -> (LinuxContextSnapshot, bool) {
    if !config.enabled {
        return (LinuxContextSnapshot::default(), false);
    }

    let mpris_fut = async {
        if config.include_mpris {
            mpris::read_mpris_context().await
        } else {
            None
        }
    };

    let window_fut = async {
        window::read_hyprland_window_bundle(&config.blocked_window_keywords).await
    };

    let system_fut = async {
        if config.include_system_stats {
            system::read_system_stats_context().await
        } else {
            None
        }
    };

    let (mpris, bundle, system) = tokio::join!(mpris_fut, window_fut, system_fut);

    let snapshot = LinuxContextSnapshot {
        mpris,
        active_window: if config.include_active_window {
            bundle.active_window
        } else {
            None
        },
        system,
    };

    (snapshot, bundle.is_fullscreen)
}

pub async fn collect_ambient_context(config: &ContextConfig) -> LinuxContextSnapshot {
    if !config.enabled {
        return LinuxContextSnapshot::default();
    }

    let mpris_fut = async {
        if config.include_mpris {
            mpris::read_mpris_context().await
        } else {
            None
        }
    };

    let window_fut = async {
        if config.include_active_window {
            window::read_active_window_context(&config.blocked_window_keywords).await
        } else {
            None
        }
    };

    let system_fut = async {
        if config.include_system_stats {
            system::read_system_stats_context().await
        } else {
            None
        }
    };

    let (mpris, active_window, system) = tokio::join!(mpris_fut, window_fut, system_fut);

    LinuxContextSnapshot {
        mpris,
        active_window,
        system,
    }
}

pub fn format_context_for_prompt(snapshot: &LinuxContextSnapshot) -> Option<String> {
    let mut lines = Vec::new();

    if let Some(mpris) = &snapshot.mpris {
        let track = if mpris.artist.is_empty() {
            mpris.title.clone()
        } else {
            format!("{} - {}", mpris.artist, mpris.title)
        };
        let player = if mpris.player.is_empty() {
            String::new()
        } else {
            format!(" ({})", mpris.player)
        };
        lines.push(format!("- Media: {}{} — {}", mpris.status, player, track));
    }

    if let Some(win) = &snapshot.active_window {
        if win.redacted {
            lines.push("- Jendela aktif: [tersembunyi demi privasi]".to_string());
        } else if !win.class.is_empty() && !win.title.is_empty() {
            lines.push(format!("- Jendela aktif: {} — {}", win.class, win.title));
        } else if !win.title.is_empty() {
            lines.push(format!("- Jendela aktif: {}", win.title));
        } else if !win.class.is_empty() {
            lines.push(format!("- Jendela aktif: {}", win.class));
        }
    }

    if let Some(sys) = &snapshot.system {
        let mut parts = Vec::new();
        if let (Some(used), Some(total), Some(pct)) =
            (sys.ram_used_gib, sys.ram_total_gib, sys.ram_used_percent)
        {
            parts.push(format!("RAM {:.1}/{:.1} GiB ({:.0}%)", used, total, pct));
        }
        if let Some(cpu_temp) = sys.cpu_temp_c {
            parts.push(format!("CPU {:.0}°C", cpu_temp));
        }
        if let Some(gpu_temp) = sys.gpu_temp_c {
            parts.push(format!("GPU {:.0}°C", gpu_temp));
        }
        if !parts.is_empty() {
            lines.push(format!("- Sistem: {}", parts.join(", ")));
        }
    }

    if lines.is_empty() {
        None
    } else {
        Some(format!(
            "[Konteks Desktop Saat Ini — latar pasif, jangan disebut tiap balasan]\n{}",
            lines.join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ambient_cache_hits_within_ttl_and_bypassed_on_force() {
        let cache = AmbientContextCache::default();
        let initial = LinuxContextSnapshot {
            mpris: Some(mpris::MprisContext {
                status: "Playing".to_string(),
                player: "firefox".to_string(),
                artist: "Artist".to_string(),
                title: "Cached Track".to_string(),
            }),
            active_window: None,
            system: None,
        };
        {
            let mut guard = cache.cached.write().await;
            *guard = Some((Instant::now(), initial));
        }

        let disabled_cfg = ContextConfig {
            enabled: false,
            ..ContextConfig::default()
        };
        assert!(cache.get_or_collect(&disabled_cfg, false).await.mpris.is_none());

        let enabled_cfg = ContextConfig {
            enabled: true,
            include_mpris: false,
            include_active_window: false,
            include_system_stats: false,
            ..ContextConfig::default()
        };
        let hit = cache.get_or_collect(&ContextConfig::default(), false).await;
        assert_eq!(hit.mpris.as_ref().map(|m| m.title.as_str()), Some("Cached Track"));

        assert!(cache.get_or_collect(&enabled_cfg, false).await.mpris.is_none());
        let forced = cache.get_or_collect(&enabled_cfg, true).await;
        assert!(forced.mpris.is_none());
    }

    #[test]
    fn formats_live_media_and_timer_line_within_token_budget() {
        assert_eq!(
            format_live_media_timer_line(Some("Paused||Artist||Track"), Some("idle")),
            None
        );

        let long_title = "Very Long Official Visualizer Title That Keeps Going On And On";
        let line = format_live_media_timer_line(
            Some(&format!("Playing||Saint House||{}", long_title)),
            Some("18:24 remaining"),
        )
        .expect("should format live line");
        assert!(line.starts_with("[Live: Playing "));
        assert!(line.contains("Lucid Timer: 18:24 remaining"));
        assert!(line.chars().count() < 160);
    }
}
