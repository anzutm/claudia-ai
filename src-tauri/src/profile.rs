use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UserProfile {
    pub call_name: String,
    pub pronouns: String,
    pub bio: String,
    pub style_notes: String,
}

impl Default for UserProfile {
    fn default() -> Self {
        Self {
            call_name: "Anzu".to_string(),
            pronouns: "aku-kamu".to_string(),
            bio: "Suka ngoding proyek pribadi, ngoprek Linux/CachyOS, video editing, main catur, Wuthering Waves, Arknights, dan baca manhwa.".to_string(),
            style_notes: "Bahasa Indonesia santai ala chat LINE dengan teman dekat, kalimat pendek, ekspresif tapi natural, hangat, lembut, cerdas, penuh rasa ingin tahu soal teknis/kode, dan sesekali sedikit playful/menggoda.".to_string(),
        }
    }
}

#[derive(Clone)]
struct CachedProfile {
    path: PathBuf,
    modified: Option<SystemTime>,
    profile: UserProfile,
}

fn profile_cache() -> &'static Mutex<Option<CachedProfile>> {
    static CACHE: OnceLock<Mutex<Option<CachedProfile>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn resolve_profile_path() -> Result<PathBuf, String> {
    let base_dir = dirs::config_dir()
        .ok_or_else(|| "Unable to determine user config directory".to_string())?;
    Ok(base_dir.join("claudia").join("profile.toml"))
}

fn load_or_create_profile_at(
    path: &Path,
    cache_slot: &Mutex<Option<CachedProfile>>,
) -> UserProfile {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let default_profile = UserProfile::default();
        if let Ok(serialized) = toml::to_string_pretty(&default_profile) {
            let _ = fs::write(path, serialized);
        }
        let modified = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        if let Ok(mut guard) = cache_slot.lock() {
            *guard = Some(CachedProfile {
                path: path.to_path_buf(),
                modified,
                profile: default_profile.clone(),
            });
        }
        return default_profile;
    }

    let current_mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    if let Ok(guard) = cache_slot.lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.path == path && current_mtime.is_some() && cached.modified == current_mtime {
                return cached.profile.clone();
            }
        }
    }

    let parsed = match fs::read_to_string(path) {
        Ok(raw) => toml::from_str::<UserProfile>(&raw).unwrap_or_else(|err| {
            eprintln!(
                "[claudia][profile] failed to parse '{}': {}",
                path.display(),
                err
            );
            UserProfile::default()
        }),
        Err(err) => {
            eprintln!(
                "[claudia][profile] failed to read '{}': {}",
                path.display(),
                err
            );
            UserProfile::default()
        }
    };

    if let Ok(mut guard) = cache_slot.lock() {
        *guard = Some(CachedProfile {
            path: path.to_path_buf(),
            modified: current_mtime,
            profile: parsed.clone(),
        });
    }

    parsed
}

pub fn load_or_create_profile() -> UserProfile {
    let Ok(path) = resolve_profile_path() else {
        return UserProfile::default();
    };
    load_or_create_profile_at(&path, profile_cache())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;
    use uuid::Uuid;

    #[test]
    fn profile_cache_hits_and_reloads_when_mtime_changes() {
        let dir = std::env::temp_dir().join(format!("claudia-profile-test-{}", Uuid::new_v4()));
        let path = dir.join("profile.toml");
        let cache: Mutex<Option<CachedProfile>> = Mutex::new(None);

        let initial = load_or_create_profile_at(&path, &cache);
        assert_eq!(initial.call_name, "Anzu");

        // Second call should reuse cache without error.
        let hit = load_or_create_profile_at(&path, &cache);
        assert_eq!(hit, initial);

        // Sleep briefly so filesystem mtime advances reliably.
        sleep(Duration::from_millis(20));
        let mut updated_profile = initial.clone();
        updated_profile.call_name = "AnzuTest".to_string();
        let serialized = toml::to_string_pretty(&updated_profile).expect("serialize");
        fs::write(&path, serialized).expect("overwrite profile");

        let reloaded = load_or_create_profile_at(&path, &cache);
        assert_eq!(reloaded.call_name, "AnzuTest");

        let _ = fs::remove_dir_all(&dir);
    }
}
