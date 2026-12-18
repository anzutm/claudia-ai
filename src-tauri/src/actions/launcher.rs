//! A desktop entry identifies a launcher, never a running session.
use gio::prelude::*;
use std::{
    cell::RefCell, collections::HashMap, fs, path::Path, rc::Rc, sync::Mutex, time::Duration,
};

const MANUAL: &str = "I can't verify a single window I opened. Please close it manually.";
pub(super) const UNVERIFIED_LAUNCH: &str = "Unable to verify the launch request.";
const UNKNOWN: &str =
    "I couldn't verify the close request. Please check the window before trying again.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTarget {
    pid: u32,
    started: u64,
    stable_id: String,
    executable: String,
}

#[derive(Default)]
pub struct LaunchedApps {
    entries: Mutex<HashMap<String, WindowTarget>>,
    operation: tokio::sync::Mutex<()>,
}

#[derive(serde::Deserialize)]
struct Client {
    pid: i64,
    #[serde(rename = "stableId")]
    stable_id: String,
    mapped: bool,
    xwayland: bool,
}

fn start_time(pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(") ")?
        .1
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

// Use GIO's launch notification, not a scan for newly appeared processes.
// D-Bus activation and launchers that hand off to another PID remain unowned.
fn launch(path: &Path, fingerprint: Option<&str>) -> Result<Option<(u32, u64)>, String> {
    let info = gio_unix::DesktopAppInfo::from_filename(path)
        .ok_or("The desktop launcher is no longer available.")?;
    // GIO has loaded the entry. Recheck after waiting for the launch lock.
    if let Some(expected) = fingerprint
        && super::app_index::launcher_fingerprint(path)? != expected
    {
        return Err("Launcher changed. Check the app and teach the skill again.".into());
    }
    let context = gio::AppLaunchContext::new();
    let ids = Rc::new(RefCell::new(Vec::new()));
    let launched = ids.clone();
    context.connect_launched(move |_, _, data| {
        let pid = gio::glib::VariantDict::new(Some(data))
            .lookup::<i32>("pid")
            .ok()
            .flatten()
            .and_then(|p| u32::try_from(p).ok());
        if let Some(pid) = pid
            && let Some(start) = start_time(pid)
        {
            launched.borrow_mut().push((pid, start));
        }
    });
    info.launch(&[], Some(&context))
        .map_err(|_| "Could not open the application.")?;
    let ids = ids.borrow();
    Ok(match ids.as_slice() {
        [only] => Some(*only),
        _ => None,
    })
}

fn unique_window(clients: &[Client], pid: u32) -> Option<&str> {
    let mut matches = clients.iter().filter(|c| c.pid == i64::from(pid));
    let c = matches.next()?;
    if matches.next().is_some()
        || !c.mapped
        || c.xwayland
        || c.stable_id.is_empty()
        || !c
            .stable_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    Some(&c.stable_id)
}

async fn identify(pid: u32, started: u64, executable: &str) -> Option<WindowTarget> {
    if start_time(pid)? != started {
        return None;
    }
    let raw = crate::overlay::run_hyprctl(&["clients", "-j"]).await?;
    let clients: Vec<Client> = serde_json::from_str(&raw).ok()?;
    let stable_id = unique_window(&clients, pid)?.to_owned();
    let path = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    if path.file_name()?.to_str()? != executable || start_time(pid)? != started {
        return None;
    }
    Some(WindowTarget {
        pid,
        started,
        stable_id,
        executable: executable.into(),
    })
}

impl LaunchedApps {
    pub async fn open(
        &self,
        id: String,
        name: String,
        path: std::path::PathBuf,
        exe: String,
        fingerprint: Option<String>,
    ) -> Result<String, String> {
        // Invalidate any earlier approval even when the new launch is handed off.
        let _operation = self.operation.lock().await;
        let previous = self.entries.lock().map_err(|_| MANUAL)?.remove(&id);
        let ambiguous = previous.is_some_and(|w| start_time(w.pid) == Some(w.started));
        let process = tauri::async_runtime::spawn_blocking(move || launch(&path, fingerprint.as_deref()))
            .await
            .map_err(|_| UNVERIFIED_LAUNCH)??;
        if !ambiguous
            && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
            && let Some((pid, started)) = process
        {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            while tokio::time::Instant::now() < deadline {
                if start_time(pid) != Some(started) {
                    break;
                }
                if let Some(window) = identify(pid, started, &exe).await {
                    self.entries.lock().map_err(|_| MANUAL)?.insert(id, window);
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        Ok(format!("Sent a launch request for {name}."))
    }

    pub async fn target(&self, id: &str, exe: &str) -> Result<WindowTarget, String> {
        let saved = self
            .entries
            .lock()
            .map_err(|_| MANUAL)?
            .get(id)
            .cloned()
            .ok_or(MANUAL)?;
        if identify(saved.pid, saved.started, exe).await.as_ref() != Some(&saved) {
            return Err(MANUAL.into());
        }
        Ok(saved)
    }

    pub async fn close(&self, id: &str, target: WindowTarget) -> Result<String, String> {
        let _operation = self.operation.lock().await;
        if self.target(id, &target.executable).await? != target {
            return Err(MANUAL.into());
        }
        self.consume(id, &target)?;
        // Check and dispatch on the compositor thread. No focused-window fallback.
        let script = format!(
            r#"
            local match = nil
            for _, w in ipairs(hl.get_windows()) do
                if w.pid == {} then
                    if match or w.xwayland or not w.mapped or w.stable_id ~= '{}' then error('changed') end
                    match = w
                end
            end
            if not match then error('missing') end
            hl.dispatch(hl.dsp.window.close({{ window = match }}))
        "#,
            target.pid, target.stable_id
        );
        match crate::overlay::run_hyprctl(&["eval", &script]).await {
            Some(out) if out.trim() == "ok" => {
                Ok("Close requested. Check the window for any save prompts.".into())
            }
            _ => Err(UNKNOWN.into()),
        }
    }

    fn consume(&self, id: &str, target: &WindowTarget) -> Result<(), String> {
        let mut entries = self.entries.lock().map_err(|_| MANUAL)?;
        if entries.get(id) != Some(target) {
            return Err(MANUAL.into());
        }
        entries.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
