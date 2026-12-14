use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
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

pub fn resolve_profile_path() -> Result<PathBuf, String> {
    let base_dir = dirs::config_dir()
        .ok_or_else(|| "Unable to determine user config directory".to_string())?;
    Ok(base_dir.join("claudia").join("profile.toml"))
}

pub fn load_or_create_profile() -> UserProfile {
    let Ok(path) = resolve_profile_path() else {
        return UserProfile::default();
    };

    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let default_profile = UserProfile::default();
        if let Ok(serialized) = toml::to_string_pretty(&default_profile) {
            let _ = fs::write(&path, serialized);
        }
        return default_profile;
    }

    match fs::read_to_string(&path) {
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
    }
}
