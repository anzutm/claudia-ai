use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex};
use tokio::time::sleep;

// Shared by the streaming and non-streaming local provider paths.
pub(super) static MODEL_ACTIVITY: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LocalOllamaModel {
    pub name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    models: Option<Vec<OllamaTagEntry>>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagEntry {
    name: Option<String>,
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OllamaPsResponse {
    models: Option<Vec<OllamaPsEntry>>,
}

#[derive(Debug, Deserialize)]
struct OllamaPsEntry {
    name: Option<String>,
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OllamaManifestBlobRef {
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OllamaManifestJson {
    config: Option<OllamaManifestBlobRef>,
    layers: Option<Vec<OllamaManifestBlobRef>>,
}

const OLLAMA_TAGS_URL: &str = "http://127.0.0.1:11434/api/tags";
const OLLAMA_PS_URL: &str = "http://127.0.0.1:11434/api/ps";
const OLLAMA_GENERATE_URL: &str = "http://127.0.0.1:11434/api/generate";
const HEALTH_CHECK_TIMEOUT_MS: u64 = 800;
const HEALTH_CACHE_TTL_SECS: u64 = 15;
const STARTUP_POLL_INTERVAL_MS: u64 = 250;
const STARTUP_MAX_WAIT_SECS: u64 = 8;
const STOP_GRACEFUL_TIMEOUT_SECS: u64 = 2;
const STOP_POLL_INTERVAL_MS: u64 = 100;

pub fn is_local_ollama_url(base_url: &str) -> bool {
    let trimmed = base_url.trim().to_ascii_lowercase();
    let without_scheme = if let Some(rest) = trimmed.strip_prefix("http://") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("https://") {
        rest
    } else {
        return false;
    };

    let authority = without_scheme
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);

    host_port == "localhost:11434" || host_port == "127.0.0.1:11434"
}

#[derive(Default)]
struct ManagedOllamaState {
    child: Option<Child>,
    last_healthy_at: Option<Instant>,
}

impl ManagedOllamaState {
    fn refresh_child_liveness(&mut self) {
        if let Some(existing) = self.child.as_mut() {
            match existing.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    self.child = None;
                    self.last_healthy_at = None;
                }
                Ok(None) => {}
            }
        }
    }

    fn has_fresh_health(&self) -> bool {
        self.last_healthy_at
            .map(|checked| checked.elapsed() < Duration::from_secs(HEALTH_CACHE_TTL_SECS))
            .unwrap_or(false)
    }

    fn mark_healthy(&mut self) {
        self.last_healthy_at = Some(Instant::now());
    }
}

pub struct OllamaProcessManager {
    state: Mutex<ManagedOllamaState>,
    http_client: Client,
}

impl Default for OllamaProcessManager {
    fn default() -> Self {
        let http_client = Client::builder()
            .timeout(Duration::from_millis(HEALTH_CHECK_TIMEOUT_MS))
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            state: Mutex::new(ManagedOllamaState::default()),
            http_client,
        }
    }
}

impl OllamaProcessManager {
    async fn is_ollama_responding(&self) -> bool {
        match self.http_client.get(OLLAMA_TAGS_URL).send().await {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        }
    }

    pub async fn ensure_running(&self, base_url: &str, context_tokens: usize) -> Result<(), String> {
        if !is_local_ollama_url(base_url) {
            return Ok(());
        }

        let mut guard = self.state.lock().await;
        guard.refresh_child_liveness();

        if guard.has_fresh_health() {
            return Ok(());
        }

        if self.is_ollama_responding().await {
            guard.mark_healthy();
            return Ok(());
        }

        if guard.child.is_none() {
            eprintln!("[claudia][ollama] starting local 'ollama serve' with low-VRAM env...");
            let spawned = Command::new("ollama")
                .arg("serve")
                .env("OLLAMA_FLASH_ATTENTION", "1")
                .env("OLLAMA_KV_CACHE_TYPE", "q8_0")
                .env("OLLAMA_CONTEXT_LENGTH", context_tokens.clamp(2048, 4096).to_string())
                .env("OLLAMA_KEEP_ALIVE", "2m")
                .env("OLLAMA_NUM_PARALLEL", "1")
                .env("OLLAMA_MAX_LOADED_MODELS", "1")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|err| match err.kind() {
                    ErrorKind::NotFound => {
                        "Binary 'ollama' tidak ditemukan. Pastikan Ollama sudah terpasang di sistem dan tersedia di PATH."
                            .to_string()
                    }
                    _ => format!("Gagal menjalankan 'ollama serve': {}", err),
                })?;

            guard.child = Some(spawned);
        }

        let deadline = Instant::now() + Duration::from_secs(STARTUP_MAX_WAIT_SECS);
        while Instant::now() < deadline {
            if self.is_ollama_responding().await {
                eprintln!("[claudia][ollama] local server is ready on 127.0.0.1:11434");
                guard.mark_healthy();
                return Ok(());
            }

            if let Some(child) = guard.child.as_mut()
                && let Ok(Some(status)) = child.try_wait()
            {
                guard.child = None;
                guard.last_healthy_at = None;
                return Err(format!(
                    "Proses 'ollama serve' berhenti lebih awal (status: {}). Pastikan tidak ada konflik port 11434 atau masalah konfigurasi Ollama.",
                    status
                ));
            }

            sleep(Duration::from_millis(STARTUP_POLL_INTERVAL_MS)).await;
        }

        Err(
            "Server Ollama lokal tidak kunjung siap dalam 8 detik. Coba jalankan 'ollama serve' manual di terminal untuk melihat log error."
                .to_string(),
        )
    }

    pub async fn stop(&self) {
        let _activity = MODEL_ACTIVITY.lock().await;
        let child = {
            let mut guard = self.state.lock().await;
            guard.last_healthy_at = None;
            guard.child.take()
        };

        if let Some(mut child) = child {
            terminate_child_async(&mut child).await;
        }
    }

    pub fn stop_blocking(&self) {
        let child = {
            let mut guard = self.state.blocking_lock();
            guard.last_healthy_at = None;
            guard.child.take()
        };

        if let Some(mut child) = child {
            terminate_child_blocking(&mut child);
        }
    }

    pub async fn list_local_models(&self) -> Result<Vec<LocalOllamaModel>, String> {
        if let Ok(resp) = self.http_client.get(OLLAMA_TAGS_URL).send().await
            && resp.status().is_success()
            && let Ok(parsed) = resp.json::<OllamaTagsResponse>().await
        {
            let mut models: BTreeMap<String, Option<u64>> = BTreeMap::new();
            for entry in parsed.models.unwrap_or_default() {
                if let Some(name) = entry.name {
                    let trimmed = name.trim().to_string();
                    if !trimmed.is_empty() {
                        models.insert(trimmed, entry.size);
                    }
                }
            }
            return Ok(models
                .into_iter()
                .map(|(name, size_bytes)| LocalOllamaModel { name, size_bytes })
                .collect());
        }

        Ok(scan_installed_ollama_manifests())
    }

    pub(crate) async fn try_unload_loaded_models(&self) -> Option<bool> {
        self.try_unload_on_slot(&MODEL_ACTIVITY).await
    }

    async fn try_unload_on_slot(&self, slot: &Mutex<()>) -> Option<bool> {
        let _idle = slot.try_lock().ok()?;
        // Hold the lifecycle lock until the last request so stop/start cannot
        // replace the managed server during the unload sequence.
        let mut state = self.state.lock().await;
        state.refresh_child_liveness();
        if state.child.is_none() {
            return Some(false);
        }

        let ps_resp = match self
            .http_client
            .get(OLLAMA_PS_URL)
            .timeout(Duration::from_millis(1500))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp,
            _ => return Some(false),
        };

        let parsed: OllamaPsResponse = match ps_resp.json().await {
            Ok(data) => data,
            Err(_) => return Some(false),
        };

        let mut model_names = Vec::new();
        for entry in parsed.models.unwrap_or_default() {
            let name = entry
                .name
                .or(entry.model)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(m) = name
                && !model_names.contains(&m)
            {
                model_names.push(m);
            }
        }

        if model_names.is_empty() {
            return Some(false);
        }

        let mut unloaded = Vec::new();
        for model in model_names {
            let payload = serde_json::json!({
                "model": model,
                "keep_alive": 0
            });
            match self
                .http_client
                .post(OLLAMA_GENERATE_URL)
                .timeout(Duration::from_secs(5))
                .json(&payload)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    eprintln!("[claudia][ollama] unloaded '{}' from VRAM (keep_alive=0)", model);
                    unloaded.push(model);
                }
                Ok(resp) => {
                    eprintln!(
                        "[claudia][ollama] failed to unload '{}' from VRAM: HTTP {}",
                        model,
                        resp.status()
                    );
                }
                Err(err) => {
                    eprintln!(
                        "[claudia][ollama] failed to unload '{}' from VRAM: {}",
                        model, err
                    );
                }
            }
        }

        Some(!unloaded.is_empty())
    }
}

fn resolve_ollama_manifests_dir() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("OLLAMA_MODELS") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("manifests"));
        }
    }
    dirs::home_dir().map(|home| home.join(".ollama").join("models").join("manifests"))
}

fn format_manifest_model_name(registry: &str, namespace: &str, model: &str, tag: &str) -> String {
    if registry == "registry.ollama.ai" && namespace == "library" {
        format!("{}:{}", model, tag)
    } else if registry == "registry.ollama.ai" {
        format!("{}/{}:{}", namespace, model, tag)
    } else {
        format!("{}/{}/{}:{}", registry, namespace, model, tag)
    }
}

fn read_manifest_size_bytes(path: &Path) -> Option<u64> {
    let raw = fs::read_to_string(path).ok()?;
    let parsed: OllamaManifestJson = serde_json::from_str(&raw).ok()?;
    let config_size = parsed.config.and_then(|c| c.size).unwrap_or(0);
    let layers_size: u64 = parsed
        .layers
        .unwrap_or_default()
        .into_iter()
        .filter_map(|layer| layer.size)
        .sum();
    let total = config_size.saturating_add(layers_size);
    if total > 0 {
        Some(total)
    } else {
        None
    }
}

fn scan_manifests_dir(manifests_root: &Path) -> Vec<LocalOllamaModel> {
    let mut found: BTreeMap<String, Option<u64>> = BTreeMap::new();
    let Ok(registries) = fs::read_dir(manifests_root) else {
        return Vec::new();
    };

    for reg_entry in registries.flatten() {
        let reg_path = reg_entry.path();
        if !reg_path.is_dir() {
            continue;
        }
        let Some(registry) = reg_entry.file_name().to_str().map(str::to_string) else {
            continue;
        };

        let Ok(namespaces) = fs::read_dir(&reg_path) else {
            continue;
        };
        for ns_entry in namespaces.flatten() {
            let ns_path = ns_entry.path();
            if !ns_path.is_dir() {
                continue;
            }
            let Some(namespace) = ns_entry.file_name().to_str().map(str::to_string) else {
                continue;
            };

            let Ok(models) = fs::read_dir(&ns_path) else {
                continue;
            };
            for model_entry in models.flatten() {
                let model_path = model_entry.path();
                if !model_path.is_dir() {
                    continue;
                }
                let Some(model_name) = model_entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };

                let Ok(tags) = fs::read_dir(&model_path) else {
                    continue;
                };
                for tag_entry in tags.flatten() {
                    let tag_path = tag_entry.path();
                    if !tag_path.is_file() {
                        continue;
                    }
                    let Some(tag) = tag_entry.file_name().to_str().map(str::to_string) else {
                        continue;
                    };

                    let display_name =
                        format_manifest_model_name(&registry, &namespace, &model_name, &tag);
                    let size_bytes = read_manifest_size_bytes(&tag_path);
                    found.insert(display_name, size_bytes);
                }
            }
        }
    }

    found
        .into_iter()
        .map(|(name, size_bytes)| LocalOllamaModel { name, size_bytes })
        .collect()
}

fn scan_installed_ollama_manifests() -> Vec<LocalOllamaModel> {
    let Some(root) = resolve_ollama_manifests_dir() else {
        return Vec::new();
    };
    scan_manifests_dir(&root)
}

fn send_sigterm(pid: u32) {
    let _ = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

async fn terminate_child_async(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }

    let pid = child.id();
    eprintln!("[claudia][ollama] stopping managed 'ollama serve' (pid={})...", pid);
    send_sigterm(pid);

    let deadline = Instant::now() + Duration::from_secs(STOP_GRACEFUL_TIMEOUT_SECS);
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            eprintln!("[claudia][ollama] stopped cleanly (pid={})", pid);
            return;
        }
        sleep(Duration::from_millis(STOP_POLL_INTERVAL_MS)).await;
    }

    eprintln!(
        "[claudia][ollama] graceful stop timed out, forcing kill (pid={})",
        pid
    );
    let _ = child.kill();
    let _ = child.wait();
}

fn terminate_child_blocking(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }

    let pid = child.id();
    eprintln!("[claudia][ollama] stopping managed 'ollama serve' (pid={})...", pid);
    send_sigterm(pid);

    let deadline = Instant::now() + Duration::from_secs(STOP_GRACEFUL_TIMEOUT_SECS);
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            eprintln!("[claudia][ollama] stopped cleanly (pid={})", pid);
            return;
        }
        std::thread::sleep(Duration::from_millis(STOP_POLL_INTERVAL_MS));
    }

    eprintln!(
        "[claudia][ollama] graceful stop timed out, forcing kill (pid={})",
        pid
    );
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn inference_slot_excludes_a_second_local_request() {
        let slot = MODEL_ACTIVITY.lock().await;
        assert!(MODEL_ACTIVITY.try_lock().is_err());
        drop(slot);
    }

    #[tokio::test]
    async fn skips_unload_for_external_server_and_during_inference() {
        let manager = OllamaProcessManager::default();
        let slot = Mutex::new(());
        assert_eq!(manager.try_unload_on_slot(&slot).await, Some(false));

        let _inference = slot.lock().await;
        let _state = manager.state.lock().await;
        let unloaded = tokio::time::timeout(
            Duration::from_secs(1),
            manager.try_unload_on_slot(&slot),
        )
        .await
        .expect("an active inference must skip unload without waiting for lifecycle state");
        assert_eq!(unloaded, None);
    }

    #[test]
    fn detects_local_ollama_urls() {
        assert!(is_local_ollama_url("http://localhost:11434/v1"));
        assert!(is_local_ollama_url("http://127.0.0.1:11434/v1"));
        assert!(is_local_ollama_url("http://localhost:11434"));
        assert!(is_local_ollama_url("HTTP://127.0.0.1:11434/v1/"));
    }

    #[test]
    fn rejects_remote_and_non_ollama_urls() {
        assert!(!is_local_ollama_url("https://api.openai.com/v1"));
        assert!(!is_local_ollama_url("http://localhost:8080/v1"));
        assert!(!is_local_ollama_url("http://192.168.1.10:11434/v1"));
        assert!(!is_local_ollama_url("http://localhost:11434.example.com/v1"));
        assert!(!is_local_ollama_url("localhost:11434/v1"));
    }

    #[test]
    fn scans_local_ollama_manifests_and_computes_sizes() {
        let temp_root =
            std::env::temp_dir().join(format!("claudia-ollama-test-{}", uuid::Uuid::new_v4()));
        let lib_model_dir = temp_root
            .join("registry.ollama.ai")
            .join("library")
            .join("qwen2.5");
        let custom_model_dir = temp_root.join("hf.co").join("user").join("custom-llm");
        fs::create_dir_all(&lib_model_dir).expect("create lib manifest dir");
        fs::create_dir_all(&custom_model_dir).expect("create custom manifest dir");

        fs::write(
            lib_model_dir.join("3b"),
            r#"{"config":{"size":500},"layers":[{"size":1000},{"size":250}]}"#,
        )
        .expect("write qwen2.5 manifest");
        fs::write(custom_model_dir.join("q4_0"), r#"{}"#).expect("write custom manifest");

        let models = scan_manifests_dir(&temp_root);
        assert_eq!(
            models,
            vec![
                LocalOllamaModel {
                    name: "hf.co/user/custom-llm:q4_0".to_string(),
                    size_bytes: None,
                },
                LocalOllamaModel {
                    name: "qwen2.5:3b".to_string(),
                    size_bytes: Some(1750),
                },
            ]
        );

        let _ = fs::remove_dir_all(&temp_root);
    }
}
