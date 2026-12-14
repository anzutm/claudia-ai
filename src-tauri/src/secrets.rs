use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const ENV_GEMINI_API_KEY: &str = "CLAUDIA_GEMINI_API_KEY";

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

    enforce_private_permissions(path)
}

fn read_secrets_file_key(path: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }

    let raw = fs::read_to_string(path).map_err(|err| {
        format!(
            "Failed to read secrets file '{}': {}",
            path.display(),
            err
        )
    })?;

    let parsed: SecretsFile = toml::from_str(&raw).map_err(|err| {
        format!(
            "Failed to parse secrets file '{}': {}",
            path.display(),
            err
        )
    })?;

    let trimmed = parsed.gemini_api_key.trim().to_string();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed))
    }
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

pub fn resolve_gemini_api_key() -> Result<Option<(String, &'static str)>, String> {
    if let Ok(env_val) = env::var(ENV_GEMINI_API_KEY) {
        let trimmed = env_val.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(Some((trimmed, "env")));
        }
    }

    let path = resolve_secrets_path()?;
    if let Some(file_key) = read_secrets_file_key(&path)? {
        return Ok(Some((file_key, "file")));
    }

    Ok(None)
}

pub fn get_api_key_status_info() -> Result<ApiKeyStatus, String> {
    match resolve_gemini_api_key()? {
        Some((key, source)) => Ok(ApiKeyStatus {
            has_api_key: true,
            source: source.to_string(),
            masked_preview: Some(mask_key(&key)),
        }),
        None => Ok(ApiKeyStatus {
            has_api_key: false,
            source: "none".to_string(),
            masked_preview: None,
        }),
    }
}

pub fn save_gemini_api_key(raw_key: &str) -> Result<ApiKeyStatus, String> {
    let trimmed = raw_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_string());
    }

    let path = resolve_secrets_path()?;
    let payload = SecretsFile {
        gemini_api_key: trimmed.to_string(),
    };
    write_secrets_file(&path, &payload)?;

    get_api_key_status_info()
}

pub fn clear_gemini_api_key() -> Result<ApiKeyStatus, String> {
    let path = resolve_secrets_path()?;
    write_secrets_file(&path, &SecretsFile::default())?;
    get_api_key_status_info()
}
