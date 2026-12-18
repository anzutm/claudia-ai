mod apps;
use crate::actions::app_index::{skill_entries, xdg_application_dirs};
use crate::actions::validator::{PomodoroCommand, ValidatedAction, validate_tool_request};
use crate::config::{ActionsConfig, AppConfig, ConfigState};
use apps::{Launch, Teaching};

use serde::{Deserialize, Serialize};

use crate::db::DbState;

use super::chat::{ActiveChatCancel, BUSY, CHAT_TURN};
use crate::actions::ApprovalContext;
use crate::actions::SkillFailure as Failure;
use crate::db::queries::get_active_session;
use crate::llm::{LlmMessage, LlmRequest, MessageRole, ToolRequest};
use rusqlite::{Connection, OptionalExtension, params};
use std::{sync::Mutex, time::Instant};
use tauri::{Manager, WebviewWindow};
use tokio::sync::watch;
use uuid::Uuid;

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq)]
enum Command<'a> {
    Teach(String, &'a str),
    Run(String),
    List,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "action",
    content = "target",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Step {
    LaunchApp(Launch),
    Focus(u32),
    Timer(u32),
    Pomodoro,
}
const USAGE: &str = "Use /teach study Focus for 25 minutes, /run study or /skills. Use a name of 1–32 letters, digits, _ or - starting with an English letter.";
const INVALID: &str = "Use up to four steps with distinct apps. Use Focus Mode or a timer for 1 to 240 minutes, or start Lucid Pomodoro. Choose only one timer type.";

pub(super) fn reserved(text: &str) -> bool {
    matches!(
        text.split_whitespace().next(),
        Some("/teach" | "/run" | "/skills")
    )
}

fn parse(text: &str) -> Result<Command<'_>, String> {
    let text = text.trim();
    if text == "/skills" {
        return Ok(Command::List);
    }
    let (verb, rest) = text.split_once(char::is_whitespace).ok_or(USAGE)?;
    let (name, instruction) = rest
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((rest.trim(), ""));
    let instruction = instruction.trim();
    if name.len() > 32
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(USAGE.into());
    }
    let name = name.to_ascii_lowercase();
    match verb {
        "/run" if instruction.is_empty() => Ok(Command::Run(name)),
        "/teach" if (1..=500).contains(&instruction.chars().count()) => {
            Ok(Command::Teach(name, instruction))
        }
        _ => Err(USAGE.into()),
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    steps: Vec<WireStep>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireStep {
    action: String,
    target: String,
    value: serde_json::Value,
}

impl Step {
    fn wire(&self) -> WireStep {
        let (action, target, value) = match self {
            Self::LaunchApp(app) => ("launch_app", app.reference.as_str(), None),
            Self::Focus(m) => ("set_focus_mode", "on", Some(m.to_string())),
            Self::Timer(m) => ("set_timer", "Timer", Some(m.to_string())),
            Self::Pomodoro => ("pomodoro_control", "start", None),
        };
        WireStep {
            action: action.into(),
            target: target.into(),
            value: value.into(),
        }
    }

    fn action(
        &self,
        cfg: &ActionsConfig,
        entries: &[crate::actions::app_index::DesktopAppEntry],
    ) -> Result<ValidatedAction, String> {
        if let Self::LaunchApp(app) = self {
            return app.resolve(entries, cfg);
        }
        let wire = self.wire();
        let request = ToolRequest {
            action: wire.action,
            target: Some(wire.target),
            value: wire.value.as_str().map(String::from),
            reason: "Reviewed skill step".into(),
        };
        let action = validate_tool_request(&request, cfg)?;
        let exact = match (self, &action) {
            (
                Self::Focus(m),
                ValidatedAction::SetFocusMode {
                    enabled: true,
                    duration_mins: Some(n),
                },
            ) => m == n,
            (
                Self::Timer(m),
                ValidatedAction::SetTimer {
                    duration_mins: n,
                    label,
                },
            ) => m == n && label == "Timer",
            (
                Self::Pomodoro,
                ValidatedAction::PomodoroControl {
                    command: PomodoroCommand::Start,
                    minutes: None,
                },
            ) => true,
            _ => false,
        };
        if !exact {
            return Err(INVALID.into());
        }
        Ok(action)
    }
}

fn decode(raw: &str) -> Result<Vec<Step>, String> {
    let proposal: Proposal = serde_json::from_str(raw).map_err(|_| INVALID)?;
    if !(1..=2).contains(&proposal.steps.len()) {
        return Err(INVALID.into());
    }
    let mut steps = Vec::new();
    for s in proposal.steps {
        let minutes = || {
            let text = s.value.as_str().ok_or(INVALID)?;
            text.parse::<u32>()
                .ok()
                .filter(|m| (1..=240).contains(m) && m.to_string() == text)
                .ok_or(INVALID)
        };
        let step = match (s.action.as_str(), s.target.as_str()) {
            ("set_focus_mode", "on") => Step::Focus(minutes()?),
            ("set_timer", "Timer") => Step::Timer(minutes()?),
            ("pomodoro_control", "start") if s.value.is_null() => Step::Pomodoro,
            _ => return Err(INVALID.into()),
        };
        if steps
            .iter()
            .any(|other| matches!(other, Step::Focus(_)) == matches!(step, Step::Focus(_)))
        {
            return Err(INVALID.into());
        }
        steps.push(step);
    }
    Ok(steps)
}

fn validate(raw: &str, cfg: &ActionsConfig) -> Result<Vec<Step>, String> {
    let steps = decode(raw)?;
    for step in &steps {
        step.action(cfg, &[])?;
    }
    Ok(steps)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Save,
    Run,
    Delete,
    Cancel,
}

#[derive(Serialize)]
pub struct Entry {
    id: String,
    name: String,
    steps: Vec<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Card {
    List {
        entries: Vec<Entry>,
    },
    Review {
        id: String,
        choice: Choice,
        name: String,
        steps: Vec<String>,
        instruction: Option<String>,
        launches: Vec<usize>,
        approved: Vec<usize>,
    },
    Result {
        lines: Vec<String>,
    },
}
const STALE: &str = "Skill review expired or changed. Request a fresh review.";
const DB_ERROR: &str = "Could not access saved skills. Check local storage and try /skills.";
const PROMPT: &str = r#"Translate the entire instruction into one or two ordered steps. Output only JSON.
Enable Focus Mode for M minutes: {"action":"set_focus_mode","target":"on","value":"M"}
Start a regular timer for M minutes: {"action":"set_timer","target":"Timer","value":"M"}
Start Lucid Pomodoro with its own settings: {"action":"pomodoro_control","target":"start","value":null}
Replace M with explicit minutes as a decimal string from 1 to 240. No custom labels, delays, repeats or combining timer and Pomodoro.
Example for focus then timer, each 25 minutes: {"steps":[{"action":"set_focus_mode","target":"on","value":"25"},{"action":"set_timer","target":"Timer","value":"25"}]}
Never infer missing values. If ANY part is unclear or unsupported return {"steps":[]}."#;

#[derive(PartialEq)]
struct Row {
    id: String,
    name: String,
    version: i64,
    raw: String,
}

impl Row {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            name: row.get(1)?,
            version: row.get(2)?,
            raw: row.get(3)?,
        })
    }

    fn steps(&self) -> Result<Vec<Step>, String> {
        match self.version {
            1 => decode(&self.raw),
            2 => {
                let steps: Vec<Step> = serde_json::from_str(&self.raw).map_err(|_| INVALID)?;
                if !(1..=4).contains(&steps.len()) {
                    return Err(INVALID.into());
                }
                let mut apps = std::collections::HashSet::new();
                let mut focus = false;
                let mut timer = false;
                for step in &steps {
                    let duplicate = match step {
                        Step::LaunchApp(a) => !apps.insert(&a.desktop_id),
                        Step::Focus(_) => std::mem::replace(&mut focus, true),
                        Step::Timer(_) | Step::Pomodoro => std::mem::replace(&mut timer, true),
                    };
                    if duplicate {
                        return Err(INVALID.into());
                    }
                }
                Ok(steps)
            }
            _ => Err("Unsupported skill version. Delete and teach again.".into()),
        }
    }

    fn preview(&self) -> Vec<String> {
        match self.steps() {
            Ok(steps) => steps.iter().map(Step::label).collect(),
            Err(_) => vec!["Invalid steps. Delete and teach again.".into()],
        }
    }
}

impl Step {
    fn label(&self) -> String {
        match self {
            Self::LaunchApp(a) => format!("Open {} ({})", a.name, a.desktop_id),
            Self::Focus(m) => format!("Enable Focus Mode for {m} min"),
            Self::Timer(m) => {
                format!("Start a {m} min timer (local reminder if Lucid cannot start)")
            }
            Self::Pomodoro => "Start Lucid Pomodoro with its current settings".into(),
        }
    }
}

struct Review {
    id: String,
    choice: Choice,
    row: Row,
    context: ApprovalContext,
    expires: Instant,
    launches: Vec<usize>,
    approved: Vec<usize>,
}

impl Review {
    fn card(&self, instruction: Option<String>) -> Card {
        Card::Review {
            id: self.id.clone(),
            choice: self.choice,
            name: self.row.name.clone(),
            steps: self.row.preview(),
            instruction,
            launches: self.launches.clone(),
            approved: self.approved.clone(),
        }
    }
}

#[derive(Default)]
pub struct Reviews(Mutex<Option<Review>>);
impl Reviews {
    pub(super) fn clear(&self) -> Result<(), String> {
        self.0.lock().map_err(|_| STALE)?.take();
        Ok(())
    }

    fn consume(&self, id: &str, choice: Choice) -> Result<Review, String> {
        let mut pending = self.0.lock().map_err(|_| STALE)?;
        if !pending.as_ref().is_some_and(|r| r.id == id) {
            return Err(STALE.into());
        }
        pending
            .take()
            .filter(|r| {
                r.expires > Instant::now() && (choice == Choice::Cancel || r.choice == choice)
            })
            .ok_or_else(|| STALE.into())
    }
}
struct Engine<'a> {
    dirs: &'a [std::path::PathBuf],
    reviews: &'a Reviews,
    cfg: &'a ConfigState,
    db: &'a DbState,
}

impl Engine<'_> {
    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.db.0.lock().map_err(|_| DB_ERROR.into())
    }

    fn context(&self, cfg: &AppConfig) -> Result<ApprovalContext, String> {
        let conn = self.conn()?;
        Ok(ApprovalContext::capture(
            &get_active_session(&conn)?.id,
            cfg,
        ))
    }

    fn current(&self, context: &ApprovalContext) -> Result<ActionsConfig, String> {
        let cfg = self.cfg.snapshot()?;
        if self.context(&cfg)? != *context {
            return Err(STALE.into());
        }
        Ok(cfg.actions)
    }

    fn preflight(&self, row: &Row, cfg: &ActionsConfig) -> Result<Vec<Step>, String> {
        let steps = row.steps()?;
        let entries = if steps.iter().any(|s| matches!(s, Step::LaunchApp(_))) {
            skill_entries(self.dirs)
        } else {
            vec![]
        };
        for step in &steps {
            step.action(cfg, &entries)?;
        }
        Ok(steps)
    }

    fn find(&self, name: &str) -> Result<Option<Row>, String> {
        self.conn()?
            .query_row(
                "SELECT id,name,schema_version,steps_json FROM user_skills WHERE name=?1",
                [name],
                Row::read,
            )
            .optional()
            .map_err(|_| DB_ERROR.into())
    }

    fn review(
        &self,
        row: Row,
        choice: Choice,
        context: ApprovalContext,
        instruction: Option<String>,
    ) -> Result<Card, String> {
        let launches = if choice == Choice::Delete {
            vec![]
        } else {
            row.steps()?
                .iter()
                .enumerate()
                .filter_map(|(i, step)| matches!(step, Step::LaunchApp(_)).then_some(i))
                .collect()
        };
        let review = Review {
            id: Uuid::new_v4().to_string(),
            choice,
            row,
            context,
            launches,
            approved: vec![],
            expires: Instant::now() + std::time::Duration::from_secs(600),
        };
        let card = review.card(instruction);
        *self.reviews.0.lock().map_err(|_| STALE)? = Some(review);
        Ok(card)
    }

    fn consent(&self, id: &str, step: usize, selected: bool) -> Result<Card, String> {
        let mut pending = self.reviews.0.lock().map_err(|_| STALE)?;
        let review = pending
            .as_mut()
            .filter(|r| {
                r.id == id
                    && r.choice == Choice::Run
                    && r.expires > Instant::now()
                    && r.launches.contains(&step)
            })
            .ok_or(STALE)?;
        if !self.current(&review.context)?.enabled {
            return Err(STALE.into());
        }
        review.approved.retain(|i| *i != step);
        if selected {
            review.approved.push(step);
        }
        Ok(review.card(None))
    }

    fn delete_review(&self, id: &str) -> Result<Card, String> {
        let row = self
            .conn()?
            .query_row(
                "SELECT id,name,schema_version,steps_json FROM user_skills WHERE id=?1",
                [id],
                Row::read,
            )
            .map_err(|_| STALE)?;
        self.review(
            row,
            Choice::Delete,
            self.context(&self.cfg.snapshot()?)?,
            None,
        )
    }

    async fn open(
        &self,
        text: &str,
        cancel: &mut watch::Receiver<bool>,
        generate: impl AsyncFnOnce(
            &AppConfig,
            &LlmRequest,
            &mut watch::Receiver<bool>,
        ) -> Result<String, String>,
    ) -> Result<Card, String> {
        let command = parse(text)?;
        self.reviews.clear()?;
        let cfg = self.cfg.snapshot()?;
        let context = self.context(&cfg)?;
        match command {
            Command::List => {
                let conn = self.conn()?;
                let mut stmt = conn
                    .prepare(
                        "SELECT id,name,schema_version,steps_json FROM user_skills ORDER BY name",
                    )
                    .map_err(|_| DB_ERROR)?;
                let rows = stmt.query_map([], Row::read).map_err(|_| DB_ERROR)?;
                let mut entries = vec![];
                for row in rows {
                    let row = row.map_err(|_| DB_ERROR)?;
                    entries.push(Entry {
                        steps: row.preview(),
                        id: row.id,
                        name: row.name,
                    });
                }
                Ok(Card::List { entries })
            }
            Command::Run(name) => {
                let row = self.find(&name)?.ok_or("Unknown skill. Check /skills.")?;
                self.preflight(&row, &cfg.actions)?;
                self.review(row, Choice::Run, context, None)
            }
            Command::Teach(name, instruction) => {
                if !cfg.actions.enabled {
                    return Err("Enable local actions before teaching skills.".into());
                }
                if self.find(&name)?.is_some() {
                    return Err(
                        "Name already saved. Choose another name or delete it in /skills.".into(),
                    );
                }
                let teaching = Teaching::parse(instruction, &cfg.actions, self.dirs)?;
                let extended = !teaching.apps.is_empty();
                let mut steps = if teaching.input.is_empty() {
                    vec![]
                } else {
                    let mut system_prompt = PROMPT.to_string();
                    if extended {
                        system_prompt.push_str(
                            "
Return exactly one step per numbered line in input order. Ignore gaps in numbering.",
                        );
                    }
                    let request = LlmRequest {
                        system_prompt,
                        temperature: 0.1,
                        messages: vec![LlmMessage {
                            role: MessageRole::User,
                            content: teaching.input,
                            reply_to_snippet: None,
                            extra_context: None,
                            image: None,
                        }],
                    };
                    let result = generate(&cfg, &request, cancel).await?;
                    if *cancel.borrow() {
                        return Err("Teaching cancelled.".into());
                    }
                    let steps = validate(&result, &self.current(&context)?)?;
                    if extended {
                        Teaching::check_order(&request.messages[0].content, &steps)?;
                    }
                    steps
                };
                for (index, app) in teaching.apps {
                    steps.insert(index, Step::LaunchApp(app));
                }
                let raw = if extended {
                    serde_json::to_string(&steps)
                } else {
                    serde_json::to_string(&Proposal {
                        steps: steps.iter().map(Step::wire).collect(),
                    })
                }
                .map_err(|_| INVALID)?;
                let row = Row {
                    id: Uuid::new_v4().to_string(),
                    name,
                    version: if extended { 2 } else { 1 },
                    raw,
                };
                if extended {
                    self.preflight(&row, &self.current(&context)?)?;
                }
                self.review(row, Choice::Save, context, Some(instruction.into()))
            }
        }
    }

    async fn decide(
        &self,
        id: &str,
        choice: Choice,
        dispatch: impl AsyncFnMut(ValidatedAction) -> Result<String, Failure>,
    ) -> Result<Card, String> {
        let Review {
            row,
            context,
            launches,
            approved,
            ..
        } = self.reviews.consume(id, choice)?;
        if choice == Choice::Run && launches.iter().any(|i| !approved.contains(i)) {
            return Err("Review the skill again and choose Open once for each app.".into());
        }
        let cfg = self.current(&context)?;
        let message = match choice {
            Choice::Cancel => "Review discarded.".into(),
            Choice::Delete => {
                let changed = self
                    .conn()?
                    .execute(
                        "DELETE FROM user_skills WHERE id=?1 AND name=?2
                     AND schema_version=?3 AND steps_json=?4",
                        params![row.id, row.name, row.version, row.raw],
                    )
                    .map_err(|_| DB_ERROR)?;
                if changed != 1 {
                    return Err(STALE.into());
                }
                format!("Deleted {}.", row.name)
            }
            Choice::Save => {
                self.preflight(&row, &cfg)?;
                self.conn()?
                    .execute(
                        "INSERT INTO user_skills(id,name,schema_version,steps_json)
                     VALUES (?1,?2,?3,?4)",
                        params![row.id, row.name, row.version, row.raw],
                    )
                    .map_err(|_| DB_ERROR)?;
                format!("Saved locally. Use /run {} to review and run.", row.name)
            }
            Choice::Run => {
                if self.find(&row.name)?.as_ref() != Some(&row) {
                    return Err(STALE.into());
                }
                let steps = self.preflight(&row, &cfg)?;
                return Ok(self.run(steps, &context, dispatch).await);
            }
        };
        Ok(Card::Result {
            lines: vec![message],
        })
    }

    async fn run(
        &self,
        steps: Vec<Step>,
        context: &ApprovalContext,
        mut dispatch: impl AsyncFnMut(ValidatedAction) -> Result<String, Failure>,
    ) -> Card {
        let mut lines = vec![];
        let mut stopped = false;
        let mut focused = false;
        for step in steps {
            if stopped {
                lines.push(format!("Skipped · {}", step.label()));
                continue;
            }
            let result = match self.current(context).and_then(|cfg| {
                let entries = if matches!(step, Step::LaunchApp(_)) {
                    skill_entries(self.dirs)
                } else {
                    vec![]
                };
                step.action(&cfg, &entries)
            }) {
                Ok(action) => dispatch(action).await,
                Err(error) => Err(Failure::Failed(error)),
            };
            stopped = result.is_err();
            let mut line = match result {
                Ok(msg) if matches!(step, Step::LaunchApp(_)) => format!("Requested · {msg}"),
                Ok(msg) => format!("Completed · {msg}"),
                Err(Failure::Failed(msg)) => format!("Failed · {}. {msg}", step.label()),
                Err(Failure::Uncertain) if matches!(step, Step::LaunchApp(_)) => format!(
                    "Uncertain · {}. Check the app before trying again.",
                    step.label()
                ),
                Err(Failure::Uncertain) => {
                    "Uncertain · Timer may have started. Check Lucid before trying again.".into()
                }
            };
            if stopped && focused {
                line.push_str(" Focus Mode remains enabled.");
            }
            focused |= !stopped && matches!(step, Step::Focus(_));
            lines.push(line);
        }
        Card::Result { lines }
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Decision {
    Consent {
        id: String,
        step: usize,
        selected: bool,
    },
    DeleteReview {
        #[serde(rename = "deleteId")]
        delete_id: String,
    },
    Respond {
        id: String,
        choice: Choice,
    },
}

#[tauri::command]
pub async fn skill_command(
    window: WebviewWindow,
    text: String,
    stream_id: String,
) -> Result<Card, String> {
    let _turn = CHAT_TURN.try_lock().map_err(|_| BUSY)?;
    if window.label() != "main" {
        return Err(USAGE.into());
    }
    let active = window.state::<ActiveChatCancel>();
    let (_guard, mut cancel) = active.register(Some(stream_id));
    let app = window.app_handle().clone();
    let engine = Engine {
        dirs: &xdg_application_dirs(),
        reviews: &window.state::<Reviews>(),
        db: &window.state::<DbState>(),
        cfg: &window.state::<ConfigState>(),
    };
    engine
        .open(&text, &mut cancel, async move |cfg, request, cancel| {
            super::investigation::generate(&app, cfg, request, cancel).await
        })
        .await
}

#[tauri::command]
pub async fn skill_decision(window: WebviewWindow, decision: Decision) -> Result<Card, String> {
    let _turn = CHAT_TURN.try_lock().map_err(|_| BUSY)?;
    if window.label() != "main" {
        return Err(STALE.into());
    }
    let app = window.app_handle().clone();
    let engine = Engine {
        dirs: &xdg_application_dirs(),
        reviews: &window.state::<Reviews>(),
        db: &window.state::<DbState>(),
        cfg: &window.state::<ConfigState>(),
    };
    match decision {
        Decision::Consent { id, step, selected } => engine.consent(&id, step, selected),
        Decision::DeleteReview { delete_id } => engine.delete_review(&delete_id),
        Decision::Respond { id, choice } => {
            engine
                .decide(&id, choice, async move |action| {
                    crate::actions::execute_skill_step(action, &app).await
                })
                .await
        }
    }
}
