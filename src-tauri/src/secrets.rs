use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

const ENV_GEMINI_API_KEY: &str = "CLAUDIA_GEMINI_API_KEY";
const ENV_OPENAI_API_KEY: &str = "CLAUDIA_OPENAI_API_KEY";

#[derive(Debug, Clone, Serialize)]
pub struct ApiKeyStatus {
    pub has_api_key: bool,
    pub source: String,
    pub masked_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct SecretsFile {
    gemini_api_key: String,
    openai_api_key: String,
}

#[derive(Clone)]
struct CachedSecrets {
    path: PathBuf,
    exists: bool,
    modified: Option<SystemTime>,
    len: u64,
    data: SecretsFile,
}

fn secrets_cache() -> &'static Mutex<Option<CachedSecrets>> {
    static CACHE: OnceLock<Mutex<Option<CachedSecrets>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn file_stamp(path: &Path) -> (bool, Option<SystemTime>, u64) {
    match fs::metadata(path) {
        Ok(meta) => (true, meta.modified().ok(), meta.len()),
        Err(_) => (false, None, 0),
    }
}

pub fn resolve_secrets_path() -> Result<PathBuf, String> {
    let base_dir = dirs::config_dir()
        .ok_or_else(|| "Unable to determine user config directory".to_string())?;
    Ok(base_dir.join("claudia").join("secrets.toml"))
}

fn mask_key(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{}••••{}", prefix, suffix)
}

#[cfg(unix)]
fn enforce_private_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(0o600);
    fs::set_permissions(path, perms).map_err(|err| {
        format!(
            "Failed to set 0600 permissions on '{}': {}",
            path.display(),
            err
        )
    })
}

#[cfg(not(unix))]
fn enforce_private_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn read_secrets_file(path: &Path) -> Result<SecretsFile, String> {
    read_secrets_file_with_cache(path, secrets_cache())
}

fn read_secrets_file_with_cache(
    path: &Path,
    cache_slot: &Mutex<Option<CachedSecrets>>,
) -> Result<SecretsFile, String> {
    let (exists, modified, len) = file_stamp(path);
    if let Ok(guard) = cache_slot.lock()
        && let Some(cached) = guard.as_ref()
        && cached.path == path
        && cached.exists == exists
        && (!exists || (modified.is_some() && cached.modified == modified && cached.len == len))
    {
        return Ok(cached.data.clone());
    }

    let parsed = if !exists {
        SecretsFile::default()
    } else {
        let raw = fs::read_to_string(path).map_err(|err| {
            format!(
                "Failed to read secrets file '{}': {}",
                path.display(),
                err
            )
        })?;

        toml::from_str::<SecretsFile>(&raw).map_err(|err| {
            format!(
                "Failed to parse secrets file '{}': {}",
                path.display(),
                err
            )
        })?
    };

    let (post_exists, post_modified, post_len) = file_stamp(path);
    if let Ok(mut guard) = cache_slot.lock() {
        *guard = Some(CachedSecrets {
            path: path.to_path_buf(),
            exists: post_exists,
            modified: post_modified,
            len: post_len,
            data: parsed.clone(),
        });
    }

    Ok(parsed)
}

fn write_secrets_file(path: &Path, data: &SecretsFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "Failed to create secrets directory '{}': {}",
                parent.display(),
                err
            )
        })?;
    }

    let serialized = toml::to_string_pretty(data)
        .map_err(|err| format!("Failed to serialize secrets file: {}", err))?;

    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options.open(path).map_err(|err| {
        format!(
            "Failed to open secrets file '{}' for writing: {}",
            path.display(),
            err
        )
    })?;

    file.write_all(serialized.as_bytes()).map_err(|err| {
        format!(
            "Failed to write secrets file '{}': {}",
            path.display(),
            err
        )
    })?;

    enforce_private_permissions(path)?;
    let (exists, modified, len) = file_stamp(path);
    if let Ok(mut guard) = secrets_cache().lock() {
        *guard = Some(CachedSecrets {
            path: path.to_path_buf(),
            exists,
            modified,
            len,
            data: data.clone(),
        });
    }
    Ok(())
}

pub fn ensure_secrets_file() -> Result<(), String> {
    let path = resolve_secrets_path()?;
    if !path.exists() {
        write_secrets_file(&path, &SecretsFile::default())?;
    } else {
        enforce_private_permissions(&path)?;
    }
    Ok(())
}

fn resolve_key_with_env(
    env_var: &str,
    extractor: impl FnOnce(&SecretsFile) -> &str,
) -> Result<Option<(String, &'static str)>, String> {
    if let Ok(env_val) = env::var(env_var) {
        let trimmed = env_val.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(Some((trimmed, "env")));
        }
    }

    let path = resolve_secrets_path()?;
    let secrets = read_secrets_file(&path)?;
    let file_key = extractor(&secrets).trim().to_string();
    if file_key.is_empty() {
        Ok(None)
    } else {
        Ok(Some((file_key, "file")))
    }
}

pub fn resolve_gemini_api_key() -> Result<Option<(String, &'static str)>, String> {
    resolve_key_with_env(ENV_GEMINI_API_KEY, |s| &s.gemini_api_key)
}

pub fn resolve_openai_api_key() -> Result<Option<(String, &'static str)>, String> {
    resolve_key_with_env(ENV_OPENAI_API_KEY, |s| &s.openai_api_key)
}

fn to_status(resolved: Option<(String, &'static str)>) -> ApiKeyStatus {
    match resolved {
        Some((key, source)) => ApiKeyStatus {
            has_api_key: true,
            source: source.to_string(),
            masked_preview: Some(mask_key(&key)),
        },
        None => ApiKeyStatus {
            has_api_key: false,
            source: "none".to_string(),
            masked_preview: None,
        },
    }
}

pub fn get_api_key_status_info() -> Result<ApiKeyStatus, String> {
    Ok(to_status(resolve_gemini_api_key()?))
}

pub fn get_openai_api_key_status_info() -> Result<ApiKeyStatus, String> {
    Ok(to_status(resolve_openai_api_key()?))
}

pub fn save_gemini_api_key(raw_key: &str) -> Result<ApiKeyStatus, String> {
    let trimmed = raw_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_string());
    }

    let path = resolve_secrets_path()?;
    let mut payload = read_secrets_file(&path)?;
    payload.gemini_api_key = trimmed.to_string();
    write_secrets_file(&path, &payload)?;

    get_api_key_status_info()
}

pub fn clear_gemini_api_key() -> Result<ApiKeyStatus, String> {
    let path = resolve_secrets_path()?;
    let mut payload = read_secrets_file(&path)?;
    payload.gemini_api_key.clear();
    write_secrets_file(&path, &payload)?;
    get_api_key_status_info()
}

pub fn save_openai_api_key(raw_key: &str) -> Result<ApiKeyStatus, String> {
    let trimmed = raw_key.trim();
    if trimmed.is_empty() {
        return Err("OpenAI API key cannot be empty".to_string());
    }

    let path = resolve_secrets_path()?;
    let mut payload = read_secrets_file(&path)?;
    payload.openai_api_key = trimmed.to_string();
    write_secrets_file(&path, &payload)?;

    get_openai_api_key_status_info()
}

pub fn clear_openai_api_key() -> Result<ApiKeyStatus, String> {
    let path = resolve_secrets_path()?;
    let mut payload = read_secrets_file(&path)?;
    payload.openai_api_key.clear();
    write_secrets_file(&path, &payload)?;
    get_openai_api_key_status_info()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_secrets_cache_invalidates_on_external_edit_or_removal() {
        let temp_dir = std::env::temp_dir().join(format!(
            "claudia-secrets-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&temp_dir).unwrap();
        let path = temp_dir.join("secrets.toml");
        let cache: Mutex<Option<CachedSecrets>> = Mutex::new(None);

        fs::write(&path, "gemini_api_key = \"first-key-1234\"\n").unwrap();
        let first = read_secrets_file_with_cache(&path, &cache).unwrap();
        assert_eq!(first.gemini_api_key, "first-key-1234");

        // External overwrite changes file length (and mtime), invalidating cache immediately.
        fs::write(&path, "gemini_api_key = \"updated-external-key-5678\"\n").unwrap();
        let updated = read_secrets_file_with_cache(&path, &cache).unwrap();
        assert_eq!(updated.gemini_api_key, "updated-external-key-5678");

        fs::remove_file(&path).unwrap();
        let removed = read_secrets_file_with_cache(&path, &cache).unwrap();
        assert!(removed.gemini_api_key.is_empty());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
