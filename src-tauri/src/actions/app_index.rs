use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::config::ActionsConfig;

const INDEX_CACHE_TTL: Duration = Duration::from_secs(120);
const MIN_FORCE_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopAppEntry {
    pub desktop_id: String,
    pub desktop_path: PathBuf,
    pub name: String,
    pub generic_name: String,
    pub keywords: Vec<String>,
    pub exec_basename: String,
}

struct CachedAppIndex {
    entries: Vec<DesktopAppEntry>,
    loaded_at: Option<Instant>,
}

static APP_INDEX_CACHE: OnceLock<Mutex<CachedAppIndex>> = OnceLock::new();

fn cache_mutex() -> &'static Mutex<CachedAppIndex> {
    APP_INDEX_CACHE.get_or_init(|| {
        Mutex::new(CachedAppIndex {
            entries: Vec::new(),
            loaded_at: None,
        })
    })
}

pub(crate) fn xdg_application_dirs() -> Vec<PathBuf> {
    let mut dirs_list = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs_list.push(home.join(".local/share/applications"));
        dirs_list.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    dirs_list.push(PathBuf::from("/usr/local/share/applications"));
    dirs_list.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs_list.push(PathBuf::from("/usr/share/applications"));
    dirs_list
}

fn extract_exec_basename(raw_exec: &str) -> String {
    let mut rest = raw_exec.trim();
    if rest.is_empty() {
        return String::new();
    }

    // Handle quoted executable path like `"/usr/bin/code" %F`
    if let Some(stripped) = rest.strip_prefix('"')
        && let Some(end_quote) = stripped.find('"')
    {
        let token = &stripped[..end_quote];
        return Path::new(token)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(token)
            .to_string();
    }

    // Skip `env` and `KEY=VALUE` wrappers when present
    let mut tokens = rest.split_whitespace().peekable();
    if tokens.peek().copied() == Some("env") {
        tokens.next();
        while let Some(tok) = tokens.peek() {
            if tok.contains('=') && !tok.starts_with('/') {
                tokens.next();
            } else {
                break;
            }
        }
    }

    if let Some(first) = tokens.next() {
        let unquoted = first.trim_matches(|c| c == '"' || c == '\'');
        rest = Path::new(unquoted)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(unquoted);
        return rest.to_string();
    }

    String::new()
}

pub fn parse_desktop_entry(
    desktop_id: &str,
    desktop_path: PathBuf,
    raw: &str,
) -> Option<DesktopAppEntry> {
    let mut in_desktop_entry = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut generic_name = String::new();
    let mut keywords_raw = String::new();
    let mut exec_raw = String::new();
    let mut no_display = false;
    let mut hidden = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_desktop_entry {
                break;
            }
            in_desktop_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();

        match key {
            "Type" => entry_type = val.to_string(),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Name" if name.is_empty() => name = val.to_string(),
            "GenericName" if generic_name.is_empty() => generic_name = val.to_string(),
            "Keywords" if keywords_raw.is_empty() => keywords_raw = val.to_string(),
            "Exec" if exec_raw.is_empty() => exec_raw = val.to_string(),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden {
        return None;
    }

    let resolved_name = if name.is_empty() {
        desktop_id
            .strip_suffix(".desktop")
            .unwrap_or(desktop_id)
            .to_string()
    } else {
        name
    };

    let keywords = keywords_raw
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    Some(DesktopAppEntry {
        desktop_id: desktop_id.to_string(),
        desktop_path,
        name: resolved_name,
        generic_name,
        keywords,
        exec_basename: extract_exec_basename(&exec_raw),
    })
}

fn collect_desktop_files_recursive(
    base_dir: &Path,
    current_dir: &Path,
    seen_ids: &mut HashSet<String>,
    out: &mut Vec<DesktopAppEntry>,
    strict: bool,
) {
    let Ok(read_dir) = fs::read_dir(current_dir) else {
        return;
    };

    let mut paths: Vec<PathBuf> = read_dir.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            if !strict || !path.is_symlink() {
                collect_desktop_files_recursive(base_dir, &path, seen_ids, out, strict);
            }
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
            continue;
        }

        let Ok(rel) = path.strip_prefix(base_dir) else {
            continue;
        };
        let desktop_id = rel.to_string_lossy().replace('/', "-");
        if seen_ids.contains(&desktop_id) {
            continue;
        }

        // A hidden, invalid or unreadable override must still mask lower-priority apps.
        if strict {
            seen_ids.insert(desktop_id.clone());
            if !path.is_file() {
                continue;
            }
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(entry) = parse_desktop_entry(&desktop_id, path, &raw) {
            seen_ids.insert(desktop_id);
            out.push(entry);
        }
    }
}

pub fn scan_xdg_desktop_apps(dirs: &[PathBuf]) -> Vec<DesktopAppEntry> {
    scan_entries(dirs, false)
}

pub(crate) fn skill_entries(dirs: &[PathBuf]) -> Vec<DesktopAppEntry> {
    scan_entries(dirs, true)
}

fn scan_entries(dirs: &[PathBuf], strict: bool) -> Vec<DesktopAppEntry> {
    let mut seen_ids = HashSet::new();
    let mut entries = Vec::new();
    for dir in dirs {
        if dir.is_dir() {
            collect_desktop_files_recursive(dir, dir, &mut seen_ids, &mut entries, strict);
        }
    }
    entries
}

fn is_blocked_token(candidate: &str, blocked_apps: &[String]) -> bool {
    let needle = candidate.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return false;
    }
    let needle_stem = needle.strip_suffix(".desktop").unwrap_or(&needle);
    blocked_apps.iter().any(|blocked| {
        let b = blocked.trim().to_ascii_lowercase();
        let b_stem = b.strip_suffix(".desktop").unwrap_or(&b);
        !b.is_empty() && (needle == b || needle_stem == b_stem)
    })
}

fn entry_is_blocked(entry: &DesktopAppEntry, blocked_apps: &[String]) -> bool {
    is_blocked_token(&entry.desktop_id, blocked_apps)
        || is_blocked_token(&entry.name, blocked_apps)
        || is_blocked_token(&entry.exec_basename, blocked_apps)
}

fn exact_match<'a>(
    entries: &'a [DesktopAppEntry],
    needle: &str,
) -> Result<Option<&'a DesktopAppEntry>, String> {
    let stem = needle.strip_suffix(".desktop").unwrap_or(needle);
    // A desktop ID/name takes precedence over a shared browser executable.
    let mut named = entries.iter().filter(|entry| {
        entry.desktop_id.eq_ignore_ascii_case(needle)
            || entry
                .desktop_id
                .trim_end_matches(".desktop")
                .eq_ignore_ascii_case(stem)
            || entry.name.eq_ignore_ascii_case(needle)
    });
    let mut executables = entries
        .iter()
        .filter(|entry| entry.exec_basename.eq_ignore_ascii_case(needle));
    let candidates = if let Some(first) = named.next() {
        (Some(first), named.next())
    } else {
        (executables.next(), executables.next())
    };
    if candidates.1.is_some() {
        return Err("Multiple apps match. Please specify the desktop ID.".into());
    }
    Ok(candidates.0)
}

pub(crate) fn launcher_fingerprint(path: &Path) -> Result<String, String> {
    use gio::glib::{ChecksumType, compute_checksum_for_data};
    const MISSING: &str = "Launcher unavailable. Check the app and teach the skill again.";
    let mut bytes = path.as_os_str().as_encoded_bytes().to_vec();
    bytes.push(0);
    bytes.extend(path.canonicalize().map_err(|_| MISSING)?.as_os_str().as_encoded_bytes());
    bytes.push(0);
    bytes.extend(fs::read(path).map_err(|_| MISSING)?);
    let digest = compute_checksum_for_data(ChecksumType::Sha256, &bytes).ok_or(MISSING)?;
    Ok(digest.to_string())
}

// Saved routines must never inherit chat's executable, keyword or fuzzy matches.
pub(crate) fn exact_skill_app<'a>(
    name: &str,
    entries: &'a [DesktopAppEntry],
    cfg: &ActionsConfig,
) -> Result<&'a DesktopAppEntry, String> {
    const INVALID: &str = "Use one exact installed app name or desktop ID, e.g. open Firefox.";
    if !cfg.enabled || is_blocked_token(name, &cfg.blocked_apps) {
        return Err("Application launch blocked by settings.".into());
    }
    let mut aliases = cfg.app_aliases.iter().filter(|(key, _)| key.trim().eq_ignore_ascii_case(name));
    let target = aliases.next().map_or(name, |(_, value)| value.trim());
    if aliases.next().is_some() || target.is_empty() || is_blocked_token(target, &cfg.blocked_apps) {
        return Err(INVALID.into());
    }
    let mut matches = entries.iter().filter(|entry| {
        entry.name.eq_ignore_ascii_case(target)
            || entry.desktop_id.eq_ignore_ascii_case(target)
            || entry.desktop_id.trim_end_matches(".desktop").eq_ignore_ascii_case(target)
    });
    let entry = matches.next().ok_or(INVALID)?;
    if matches.next().is_some() || entry_is_blocked(entry, &cfg.blocked_apps) {
        return Err("App is ambiguous or blocked. Check its desktop ID and permissions.".into());
    }
    Ok(entry)
}

fn score_entry(entry: &DesktopAppEntry, query_lower: &str) -> u32 {
    if query_lower.len() < 2 {
        return 0;
    }

    let id_lower = entry.desktop_id.to_ascii_lowercase();
    let id_stem = id_lower.strip_suffix(".desktop").unwrap_or(&id_lower);
    let name_lower = entry.name.to_ascii_lowercase();
    let exec_lower = entry.exec_basename.to_ascii_lowercase();
    let generic_lower = entry.generic_name.to_ascii_lowercase();

    if name_lower.starts_with(query_lower) {
        return 90;
    }
    if id_stem.starts_with(query_lower) {
        return 85;
    }
    if !exec_lower.is_empty() && exec_lower.starts_with(query_lower) {
        return 80;
    }
    if name_lower.contains(query_lower) {
        return 65;
    }
    if id_stem.contains(query_lower) {
        return 60;
    }
    if !exec_lower.is_empty() && exec_lower.contains(query_lower) {
        return 55;
    }
    if !generic_lower.is_empty() && generic_lower.contains(query_lower) {
        return 40;
    }
    if entry
        .keywords
        .iter()
        .any(|kw| kw.to_ascii_lowercase().contains(query_lower))
    {
        return 35;
    }

    0
}

pub fn match_app_in_entries<'a>(
    raw_query: &str,
    entries: &'a [DesktopAppEntry],
    aliases: &HashMap<String, String>,
    blocked_apps: &[String],
) -> Result<&'a DesktopAppEntry, String> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err("Invalid application name.".to_string());
    }

    let query_lower = trimmed.to_ascii_lowercase();
    if is_blocked_token(&query_lower, blocked_apps) {
        return Err(format!("Application '{}' is blocked by configuration.", trimmed));
    }

    // Tier 1: Custom alias lookup
    if let Some((_, target_alias)) = aliases
        .iter()
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(&query_lower))
    {
        let alias_lower = target_alias.trim().to_ascii_lowercase();
        if let Some(entry) = exact_match(entries, &alias_lower)? {
            if entry_is_blocked(entry, blocked_apps) {
                return Err(format!("Application '{}' is blocked by configuration.", entry.name));
            }
            return Ok(entry);
        }
    }

    // Tier 2: Exact match on desktop_id, stem, Name, or Exec basename
    if let Some(entry) = exact_match(entries, &query_lower)? {
        if entry_is_blocked(entry, blocked_apps) {
            return Err(format!("Application '{}' is blocked by configuration.", entry.name));
        }
        return Ok(entry);
    }

    // Tier 3: Scored prefix/substring/keyword match
    let mut scored: Vec<(u32, &DesktopAppEntry)> = entries
        .iter()
        .filter_map(|entry| {
            let s = score_entry(entry, &query_lower);
            if s >= 35 {
                Some((s, entry))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));

    if let Some((best_score, best_entry)) = scored.first().copied() {
        let is_ambiguous = scored
            .get(1)
            .map(|(second_score, _)| *second_score == best_score)
            .unwrap_or(false);

        if is_ambiguous {
            return Err(format!(
                "Application '{}' is ambiguous across multiple installed launchers. Please use a more specific name or configure [actions.app_aliases].",
                trimmed
            ));
        }

        if entry_is_blocked(best_entry, blocked_apps) {
            return Err(format!(
                "Application '{}' is blocked by configuration.",
                best_entry.name
            ));
        }

        return Ok(best_entry);
    }

    Err(format!(
        "Application '{}' was not found in installed desktop launchers. Use open_url for websites that are not installed as a desktop app or PWA.",
        trimmed
    ))
}

pub fn resolve_desktop_app(raw_query: &str, config: &ActionsConfig) -> Result<DesktopAppEntry, String> {
    let dirs = xdg_application_dirs();
    let mut guard = cache_mutex()
        .lock()
        .map_err(|_| "App index cache lock poisoned".to_string())?;

    let needs_initial_or_ttl = guard
        .loaded_at
        .map(|t| t.elapsed() >= INDEX_CACHE_TTL)
        .unwrap_or(true);

    if needs_initial_or_ttl {
        guard.entries = scan_xdg_desktop_apps(&dirs);
        guard.loaded_at = Some(Instant::now());
    }

    match match_app_in_entries(
        raw_query,
        &guard.entries,
        &config.app_aliases,
        &config.blocked_apps,
    ) {
        Ok(entry) => Ok(entry.clone()),
        Err(first_err) => {
            let can_force_refresh = guard
                .loaded_at
                .map(|t| t.elapsed() >= MIN_FORCE_REFRESH_INTERVAL)
                .unwrap_or(true);

            if can_force_refresh {
                guard.entries = scan_xdg_desktop_apps(&dirs);
                guard.loaded_at = Some(Instant::now());
                if let Ok(entry) = match_app_in_entries(
                    raw_query,
                    &guard.entries,
                    &config.app_aliases,
                    &config.blocked_apps,
                ) {
                    return Ok(entry.clone());
                }
            }
            Err(first_err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn shared_browser_and_pwa_do_not_resolve_by_order() {
        let entries = ["Work Mail", "Work Docs"].map(|name| {
            parse_desktop_entry(
                &format!("{name}.desktop"),
                PathBuf::new(),
                &format!("[Desktop Entry]\nType=Application\nName={name}\nExec=chrome --app"),
            )
            .unwrap()
        });
        for query in ["chrome", "Work"] {
            assert!(match_app_in_entries(query, &entries, &HashMap::new(), &[]).is_err());
        }
        assert_eq!(
            match_app_in_entries("Work Mail", &entries, &HashMap::new(), &[]).unwrap(),
            &entries[0]
        );
    }

    #[test]
    fn parses_desktop_entry_and_extracts_exec_basename() {
        let raw = r#"
[Desktop Entry]
Type=Application
Name=Visual Studio Code
GenericName=Text Editor
Keywords=vscode;editor;code;
Exec=/usr/share/code/code --unity-launch %F
Icon=vscode

[Desktop Action new-empty-window]
Name=New Empty Window
Exec=/usr/share/code/code --new-window %F
"#;
        let parsed = parse_desktop_entry("code.desktop", PathBuf::from("/usr/share/applications/code.desktop"), raw)
            .expect("should parse valid desktop entry");
        assert_eq!(parsed.name, "Visual Studio Code");
        assert_eq!(parsed.generic_name, "Text Editor");
        assert_eq!(parsed.exec_basename, "code");
        assert_eq!(parsed.keywords, vec!["vscode", "editor", "code"]);
    }

    #[test]
    fn filters_nodisplay_hidden_and_non_application_entries() {
        let temp_dir = std::env::temp_dir().join(format!("claudia-xdg-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).unwrap();

        fs::write(
            temp_dir.join("visible.desktop"),
            "[Desktop Entry]\nType=Application\nName=Kitty\nExec=kitty\n",
        )
        .unwrap();
        fs::write(
            temp_dir.join("nodisplay.desktop"),
            "[Desktop Entry]\nType=Application\nNoDisplay=true\nName=Hidden Helper\nExec=helper\n",
        )
        .unwrap();
        fs::write(
            temp_dir.join("hidden.desktop"),
            "[Desktop Entry]\nType=Application\nHidden=true\nName=Deleted App\nExec=deleted\n",
        )
        .unwrap();
        fs::write(
            temp_dir.join("link.desktop"),
            "[Desktop Entry]\nType=Link\nName=Docs Link\nURL=https://example.com\n",
        )
        .unwrap();

        let scanned = scan_xdg_desktop_apps(std::slice::from_ref(&temp_dir));
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].desktop_id, "visible.desktop");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn matches_exact_alias_substring_and_respects_blocked_apps() {
        let entries = vec![
            DesktopAppEntry {
                desktop_id: "kitty.desktop".to_string(),
                desktop_path: PathBuf::from("/usr/share/applications/kitty.desktop"),
                name: "kitty".to_string(),
                generic_name: "Terminal emulator".to_string(),
                keywords: vec!["terminal".to_string()],
                exec_basename: "kitty".to_string(),
            },
            DesktopAppEntry {
                desktop_id: "code.desktop".to_string(),
                desktop_path: PathBuf::from("/home/u/.local/share/applications/code.desktop"),
                name: "Visual Studio Code".to_string(),
                generic_name: "Code Editor".to_string(),
                keywords: vec!["vscode".to_string()],
                exec_basename: "code".to_string(),
            },
            DesktopAppEntry {
                desktop_id: "com.obsproject.Studio.desktop".to_string(),
                desktop_path: PathBuf::from("/usr/share/applications/com.obsproject.Studio.desktop"),
                name: "OBS Studio".to_string(),
                generic_name: "Screen Recorder".to_string(),
                keywords: vec!["stream".to_string()],
                exec_basename: "obs".to_string(),
            },
            DesktopAppEntry {
                desktop_id: "gparted.desktop".to_string(),
                desktop_path: PathBuf::from("/usr/share/applications/gparted.desktop"),
                name: "GParted".to_string(),
                generic_name: "Partition Editor".to_string(),
                keywords: vec![],
                exec_basename: "gparted".to_string(),
            },
        ];

        let mut aliases = HashMap::new();
        aliases.insert("vscode".to_string(), "code.desktop".to_string());
        let blocked = vec!["gparted".to_string()];

        assert_eq!(
            match_app_in_entries("kitty", &entries, &aliases, &blocked)
                .unwrap()
                .desktop_id,
            "kitty.desktop"
        );
        assert_eq!(
            match_app_in_entries("vscode", &entries, &aliases, &blocked)
                .unwrap()
                .desktop_id,
            "code.desktop"
        );
        assert_eq!(
            match_app_in_entries("obs", &entries, &aliases, &blocked)
                .unwrap()
                .desktop_id,
            "com.obsproject.Studio.desktop"
        );
        assert!(match_app_in_entries("gparted", &entries, &aliases, &blocked).is_err());
        assert!(match_app_in_entries("github", &entries, &aliases, &blocked).is_err());
    }
}
