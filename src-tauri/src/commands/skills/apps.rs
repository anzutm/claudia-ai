// Only explicit user clauses can create launch steps. The provider's schema
// remains restricted to Focus Mode and timers.
use super::{INVALID, Step};
use crate::actions::app_index::launcher_fingerprint;
use crate::actions::{
    app_index::{DesktopAppEntry, exact_skill_app, skill_entries},
    validator::{ValidatedAction, app_intent, validate_app_intent},
};
use crate::config::ActionsConfig;
use crate::llm::ToolRequest;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const REWRITE: &str = "Name one exact app per step. Try /teach work open Firefox then focus for 25 minutes. No paths, options or close requests.";
const CHANGED: &str =
    "The launcher changed or is unavailable. Check the app and teach the skill again.";

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Launch {
    pub reference: String,
    pub desktop_id: String,
    pub name: String,
    fingerprint: String,
}

fn valid_reference(text: &str) -> bool {
    !text.is_empty()
        && !text.contains("..")
        && !text.split_whitespace().any(|w| w.starts_with('-'))
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-+()".contains(c))
}

impl Launch {
    fn pin(reference: &str, entry: &DesktopAppEntry) -> Result<Self, String> {
        if !valid_reference(reference)
            || !valid_reference(&entry.desktop_id)
            || entry.name.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return Err(REWRITE.into());
        }
        let fingerprint = launcher_fingerprint(&entry.desktop_path)?;
        Ok(Self {
            reference: reference.into(),
            desktop_id: entry.desktop_id.clone(),
            name: entry.name.clone(),
            fingerprint,
        })
    }

    pub fn resolve(
        &self,
        entries: &[DesktopAppEntry],
        cfg: &ActionsConfig,
    ) -> Result<ValidatedAction, String> {
        let entry = exact_skill_app(&self.reference, entries, cfg)?;
        if self != &Self::pin(&self.reference, entry)? {
            return Err(CHANGED.into());
        }
        Ok(ValidatedAction::LaunchApp {
            fingerprint: Some(self.fingerprint.clone()),
            desktop_id: entry.desktop_id.clone(),
            display_name: entry.name.clone(),
            desktop_path: entry.desktop_path.clone(),
            exec_basename: entry.exec_basename.clone(),
        })
    }
}

fn mentions_app(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|word| {
        matches!(
            word.to_ascii_lowercase().as_str(),
            "open"
                | "launch"
                | "buka"
                | "bukakan"
                | "bukain"
                | "close"
                | "tutup"
                | "tutupkan"
                | "tutupin"
        )
    })
}

pub(super) struct Teaching {
    pub input: String,
    pub apps: Vec<(usize, Launch)>,
}

impl Teaching {
    // Launch positions stay local. The reply array must map back to the
    // numbered lines, without swapping distinct actions around app launches.
    pub fn check_order(input: &str, steps: &[Step]) -> Result<(), String> {
        if input.lines().count() != steps.len() {
            return Err(INVALID.into());
        }
        for (line, step) in input.lines().zip(steps) {
            for word in line.split(|c: char| !c.is_alphanumeric()) {
                let matches = match word.to_ascii_lowercase().as_str() {
                    "focus" | "fokus" => matches!(step, Step::Focus(_)),
                    "timer" | "countdown" => matches!(step, Step::Timer(_)),
                    "pomodoro" => matches!(step, Step::Pomodoro),
                    _ => true,
                };
                if !matches {
                    return Err(
                        "The proposed order did not match. Teach again with one action per line."
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }

    pub fn parse(instruction: &str, cfg: &ActionsConfig, dirs: &[PathBuf]) -> Result<Self, String> {
        if !mentions_app(instruction) {
            return Ok(Self {
                input: instruction.into(),
                apps: vec![],
            });
        }
        let mut clauses = Vec::new();
        for line in instruction.lines() {
            let mut words = Vec::new();
            for word in line.split_whitespace() {
                if word.eq_ignore_ascii_case("then") || word.eq_ignore_ascii_case("lalu") {
                    clauses.push(words.join(" "));
                    words.clear();
                } else {
                    words.push(word);
                }
            }
            clauses.push(words.join(" "));
        }
        if clauses.len() > 4 {
            return Err(
                "A skill can have up to four steps. Remove extra steps and try again.".into(),
            );
        }
        if clauses.iter().any(String::is_empty)
            || instruction.contains(['?', ';', '/', '\\', '|', '&', '`', '$'])
            || instruction.split(|c: char| !c.is_alphabetic()).any(|w| {
                matches!(
                    w.to_ascii_lowercase().as_str(),
                    "not"
                        | "never"
                        | "dont"
                        | "jangan"
                        | "tidak"
                        | "bukan"
                        | "tanpa"
                        | "without"
                        | "instead"
                        | "except"
                        | "kecuali"
                )
            })
        {
            return Err(REWRITE.into());
        }
        let entries = skill_entries(dirs);
        let mut remaining = Vec::new();
        let mut apps: Vec<(usize, Launch)> = Vec::new();
        for (index, clause) in clauses.iter().enumerate() {
            if !mentions_app(clause) {
                remaining.push(format!("{}. {clause}", index + 1));
                continue;
            }
            let Some(("launch_app", reference)) = app_intent(clause) else {
                return Err(REWRITE.into());
            };
            if !valid_reference(&reference) {
                return Err(REWRITE.into());
            }
            let req = ToolRequest {
                action: "launch_app".into(),
                target: Some(reference.clone()),
                value: None,
                reason: "Explicit skill step".into(),
            };
            validate_app_intent(&req, clause, cfg)?;
            let entry = exact_skill_app(&reference, &entries, cfg)?;
            if apps
                .iter()
                .any(|(_, app)| app.desktop_id == entry.desktop_id)
            {
                return Err("Use each application only once.".into());
            }
            apps.push((index, Launch::pin(&reference, entry)?));
        }
        if remaining.len() > 2 {
            return Err(INVALID.into());
        }
        Ok(Self {
            input: remaining.join("\n"),
            apps,
        })
    }
}
