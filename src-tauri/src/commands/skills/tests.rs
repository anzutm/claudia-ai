use super::*;
use rusqlite::Connection;

const STUDY: &str = r#"{"steps":[{"action":"set_focus_mode","target":"on","value":"25"},{"action":"set_timer","target":"Timer","value":"25"}]}"#;
const POMO: &str = r#"{"action":"pomodoro_control","target":"start","value":null}"#;

fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    crate::db::run_migrations(&db).unwrap();
    db
}

#[test]
fn skills_migrate_without_losing_sessions_and_enforce_unique_names() {
    let db = database();
    let id = crate::db::queries::create_session(&db, "Existing")
        .unwrap()
        .id;
    crate::db::run_migrations(&db).unwrap();
    assert_eq!(crate::db::queries::get_active_session(&db).unwrap().id, id);
    let insert = "INSERT INTO user_skills VALUES ('1','study',1,?1)";
    assert_eq!(db.execute(insert, [STUDY]).ok(), Some(1));
    assert!(
        db.execute("INSERT INTO user_skills VALUES ('2','study',1,?1)", [STUDY])
            .is_err()
    );
}

#[test]
fn skill_commands_require_exact_names_and_fixed_arguments() {
    assert_eq!(
        parse(" /teach Deep_Work  Fokus 25 menit ").unwrap(),
        Command::Teach("deep_work".into(), "Fokus 25 menit")
    );
    assert_eq!(parse("/run STUDY").unwrap(), Command::Run("study".into()));
    assert_eq!(parse("/skills").unwrap(), Command::List);
    for s in [
        "/run",
        "/run study 45",
        "/teach 1study timer",
        "/teach å hi",
        "/teach study ",
        "/skills more",
        "/teach me! hello",
    ] {
        assert!(reserved(s) && parse(s).is_err(), "{s}");
    }
    assert!(parse(&format!("/teach x {}", "a".repeat(501))).is_err());
    for s in [
        "tell me /run study",
        "/runner",
        "/investigate time",
        "/teaching",
    ] {
        assert!(!reserved(s));
    }
}

#[test]
fn skill_contract_preserves_order_and_rejects_partial_or_coerced_results() {
    let cfg = ActionsConfig::default();
    let steps = validate(STUDY, &cfg).unwrap();
    assert_eq!(steps, vec![Step::Focus(25), Step::Timer(25)]);
    let pomo = format!(r#"{{"steps":[{POMO}]}}"#);
    assert_eq!(validate(&pomo, &cfg).unwrap(), vec![Step::Pomodoro]);
    for bad in [
        STUDY.replace("25", "241"),
        STUDY.replace("25", "025"),
        STUDY.replace("25", "0"),
        STUDY.replace("25", "-1"),
        STUDY.replace("\"25\"", "25"),
        STUDY.replace("Timer", "custom"),
        STUDY.replace("set_timer", "launch_app"),
        STUDY.replace("\"on\"", "\"off\""),
        STUDY.replace("set_focus_mode", "copy_to_clipboard"),
        STUDY.replace("]}", &format!(",{POMO}]}}")),
        STUDY
            .replace("set_timer", "set_focus_mode")
            .replace("Timer", "on"),
        STUDY.replace(
            r#"{"action":"set_focus_mode","target":"on","value":"25"}"#,
            POMO,
        ),
        STUDY.replace("\"steps\"", "\"allow\":true,\"steps\""),
        STUDY.replace("\"action\"", "\"reason\":1,\"action\""),
        pomo.replace(",\"value\":null", ""),
        pomo.replace("start", "resume"),
        r#"{"steps":[]}"#.into(),
    ] {
        assert!(validate(&bad, &cfg).is_err(), "{bad}");
    }
    assert!(
        validate(
            STUDY,
            &ActionsConfig {
                enabled: false,
                ..cfg
            }
        )
        .is_err()
    );
}

struct Fixture {
    reviews: Reviews,
    cfg: ConfigState,
    db: DbState,
}
impl Fixture {
    fn new() -> Self {
        Self {
            reviews: Reviews::default(),
            cfg: ConfigState::new(AppConfig::default(), Default::default()),
            db: DbState(Mutex::new(database())),
        }
    }
    fn engine(&self) -> Engine<'_> {
        Engine {
            reviews: &self.reviews,
            cfg: &self.cfg,
            db: &self.db,
            dirs: &[],
        }
    }
}
fn review(card: Card, expected: Choice) -> String {
    let Card::Review {
        id, choice, steps, ..
    } = card
    else {
        panic!("expected a review")
    };
    assert_eq!(choice, expected);
    assert!(!steps.is_empty());
    id
}

async fn offline(
    _: &AppConfig,
    _: &LlmRequest,
    _: &mut watch::Receiver<bool>,
) -> Result<String, String> {
    panic!("unexpected inference")
}

async fn no_action(_: ValidatedAction) -> Result<String, Failure> {
    panic!("unexpected desktop effect")
}

async fn draft(e: &Engine<'_>) -> String {
    let card = e
        .open(
            "/teach study Focus for 25 min",
            &mut watch::channel(false).1,
            async |_, _, _| Ok(STUDY.into()),
        )
        .await
        .unwrap();
    if let Card::Review {
        steps, instruction, ..
    } = &card
    {
        assert_eq!(steps.len(), 2);
        assert!(steps[0].contains("25") && steps[1].contains("25"));
        assert_eq!(instruction.as_deref(), Some("Focus for 25 min"));
    }
    review(card, Choice::Save)
}

async fn save(e: &Engine<'_>) {
    let id = draft(e).await;
    e.decide(&id, Choice::Save, no_action).await.unwrap();
}

async fn run_review(e: &Engine<'_>) -> String {
    review(
        e.open("/run STUDY", &mut watch::channel(false).1, offline)
            .await
            .unwrap(),
        Choice::Run,
    )
}

#[tokio::test]
async fn skill_draft_and_discard_have_no_effect_even_with_an_unwanted_second_step() {
    let f = Fixture::new();
    let e = f.engine();
    let id = draft(&e).await;
    e.decide(&id, Choice::Cancel, no_action).await.unwrap();
    assert!(e.decide(&id, Choice::Save, no_action).await.is_err());
    assert!(
        e.open("/run study", &mut watch::channel(false).1, offline)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn skill_reopens_offline_and_deletes_corrupt_version_while_disabled() {
    let f = Fixture::new();
    let e = f.engine();
    save(&e).await;
    let mut cancel = watch::channel(false).1;
    assert!(
        e.open("/teach study start pomodoro", &mut cancel, offline)
            .await
            .is_err()
    );
    let restarted = Reviews::default();
    let e = Engine {
        reviews: &restarted,
        ..e
    };
    f.cfg.config.write().unwrap().llm.provider = "openai_compat".into();
    let id = run_review(&e).await;
    let mut actions = vec![];
    e.decide(&id, Choice::Run, async |action: ValidatedAction| {
        actions.push(action.action_type());
        Ok("ok".into())
    })
    .await
    .unwrap();
    assert_eq!(actions, ["set_focus_mode", "set_timer"]);
    {
        let db = f.db.0.lock().unwrap();
        let json: String = db
            .query_row("SELECT steps_json FROM user_skills", [], |r| r.get(0))
            .unwrap();
        assert_eq!(json, STUDY);
        assert_eq!(
            db.query_row("SELECT count(*) FROM messages", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        db.execute("UPDATE user_skills SET schema_version=9", [])
            .unwrap();
    }
    assert!(e.open("/run study", &mut cancel, offline).await.is_err());
    f.cfg.config.write().unwrap().actions.enabled = false;
    assert!(
        e.open("/teach new timer", &mut cancel, offline)
            .await
            .is_err()
    );
    let Card::List { entries } = e.open("/skills", &mut cancel, offline).await.unwrap() else {
        panic!()
    };
    assert_eq!(entries[0].name, "study");
    let id = review(e.delete_review(&entries[0].id).unwrap(), Choice::Delete);
    e.decide(&id, Choice::Delete, no_action).await.unwrap();
    f.cfg.config.write().unwrap().actions.enabled = true;
    save(&e).await;
}

#[tokio::test]
async fn skill_approval_rejects_wrong_purpose_expiry_forgery_model_and_row_changes() {
    let f = Fixture::new();
    let e = f.engine();
    let id = draft(&e).await;
    assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
    save(&e).await;
    let old = run_review(&e).await;
    let id = run_review(&e).await;
    assert!(e.decide(&old, Choice::Run, no_action).await.is_err());
    assert!(e.decide("forged", Choice::Run, no_action).await.is_err());
    f.reviews.0.lock().unwrap().as_mut().unwrap().expires = Instant::now();
    assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
    let id = run_review(&e).await;
    f.cfg.config.write().unwrap().llm.model = "changed".into();
    assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
    let id = run_review(&e).await;
    f.db.0
        .lock()
        .unwrap()
        .execute(
            "UPDATE user_skills SET steps_json=?1",
            [STUDY.replace("25", "30")],
        )
        .unwrap();
    assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
}

#[tokio::test]
async fn skill_stop_failure_and_context_change_never_publish_a_draft() {
    let f = Fixture::new();
    let e = f.engine();
    for case in ["stop", "model", "error", "invalid"] {
        let (stop, mut cancel) = watch::channel(false);
        let mut called = false;
        let result = e
            .open("/teach test start timer", &mut cancel, async |_, _, _| {
                called = true;
                match case {
                    "stop" => stop.send(true).unwrap(),
                    "model" => f.cfg.config.write().unwrap().llm.model.push('x'),
                    "error" => return Err("provider offline".into()),
                    _ => return Ok("{}".into()),
                }
                Ok(STUDY.into())
            })
            .await;
        assert!(called && result.is_err() && f.reviews.0.lock().unwrap().is_none());
    }
}

#[tokio::test]
async fn skill_replay_runs_in_order_once_or_stops_on_policy_change_or_failure() {
    for case in ["ok", "disable", "failure", "timeout"] {
        let f = Fixture::new();
        let e = f.engine();
        save(&e).await;
        let id = run_review(&e).await;
        let mut sent = Vec::new();
        let Card::Result { lines } = e
            .decide(&id, Choice::Run, async |action: ValidatedAction| {
                sent.push(action.action_type());
                match case {
                    "disable" => f.cfg.config.write().unwrap().actions.enabled = false,
                    "failure" if sent.len() == 2 => {
                        return Err(Failure::Failed("Unavailable".into()));
                    }
                    "timeout" => return Err(Failure::Uncertain),
                    _ => {}
                }
                Ok("done".into())
            })
            .await
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(lines.len(), 2);
        if matches!(case, "disable" | "timeout") {
            assert_eq!(sent, ["set_focus_mode"]);
        } else {
            assert_eq!(sent, ["set_focus_mode", "set_timer"]);
        }
        match case {
            "ok" => assert!(lines.iter().all(|l| l.contains("Completed"))),
            "disable" | "failure" => {
                assert!(lines[1].contains("Failed") && lines[1].contains("Focus"))
            }
            _ => assert!(lines[0].contains("Uncertain") && lines[1].contains("Skipped")),
        }
        assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
    }
}

async fn fixture_response(
    provider: &str,
    instruction: &'static str,
    request: &LlmRequest,
    cancel: &mut watch::Receiver<bool>,
) -> Result<String, String> {
    use crate::llm::{
        LlmProvider, gemini::GeminiProvider, openai_compat::OpenAiCompatibleProvider,
    };
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (adapter, body): (Box<dyn LlmProvider>, _) = if provider == "gemini" {
        (
            Box::new(
                GeminiProvider::with_base_url(url, "fixture".into(), "gemini-2.5-flash".into())
                    .unwrap(),
            ),
            json!({"candidates":[{"content":{"parts":[{"text":STUDY}]},"finishReason":"STOP"}]}),
        )
    } else {
        (
            Box::new(OpenAiCompatibleProvider::new(url, "fixture".into(), None).unwrap()),
            json!({"choices":[{"message":{"content":STUDY},"finish_reason":"stop"}]}),
        )
    };
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut length = 0;
        for line in reader.by_ref().lines() {
            let line = line.unwrap();
            if line.is_empty() {
                break;
            }
            if let Some(len) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = len.trim().parse().unwrap();
            }
        }
        let mut buf = vec![0; length];
        reader.read_exact(&mut buf).unwrap();
        let payload = String::from_utf8(buf).unwrap();
        assert!(payload.contains(instruction) && !payload.contains("confidential"));
        let body = body.to_string();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let raw = adapter
        .generate_json_once(request, cancel)
        .await
        .map_err(|err| err.to_user_message())?;
    server.join().unwrap();
    Ok(raw)
}

#[tokio::test]
async fn skill_teaching_sends_only_instruction_to_each_selected_adapter() {
    for provider in ["gemini", "openai_compat"] {
        for instruction in [
            "Enable focus for 25 minutes and set a 25 minute timer",
            "Aktifkan fokus 25 menit lalu timer 25 menit",
        ] {
            let f = Fixture::new();
            f.cfg.config.write().unwrap().llm.provider = provider.into();
            let e = f.engine();
            let command = format!("/teach confidential {instruction}");
            let mut cancel_rx = watch::channel(false).1;
            let result = e
                .open(&command, &mut cancel_rx, async |cfg, request, cancel| {
                    assert_eq!(cfg.llm.provider, provider);
                    assert_eq!(request.messages.len(), 1);
                    let msg = &request.messages[0];
                    assert_eq!(msg.content, instruction);
                    assert!(
                        msg.image.is_none()
                            && msg.extra_context.is_none()
                            && msg.reply_to_snippet.is_none()
                    );
                    fixture_response(provider, instruction, request, cancel).await
                })
                .await
                .unwrap();
            let Card::Review { steps, .. } = result else {
                panic!()
            };
            assert!(steps[0].contains("Focus") && steps[1].contains("25"));
        }
    }
}

#[test]
fn fifth_action_explains_the_four_step_limit() {
    let instruction = "open Alpha then open Beta then open Gamma then open Delta then open Epsilon";
    let error = Teaching::parse(instruction, &ActionsConfig::default(), &[])
        .err()
        .expect("a fifth action must be rejected");
    assert!(error.contains("up to four steps"), "{error}");
}

#[tokio::test]
async fn skill_unresolved_or_unsafe_launch_never_reaches_the_provider() {
    let f = Fixture::new();
    let e = f.engine();
    for command in [
        "open NonexistentClaudiaTestApp",
        "jangan buka Alpha",
        "close Alpha",
        "open Alpha --flag",
        "buka /tmp/Alpha",
        "open https://example.com",
        "please open Alpha?",
        "focus for 10 minutes then open Alpha; launch Beta",
        "open Alpha and open Beta",
        "open Alpha then then open Beta",
        "open Alpha then open Beta then open Gamma then open Delta then open Epsilon",
    ] {
        let mut called = false;
        let result = e
            .open(
                &format!("/teach test {command}"),
                &mut watch::channel(false).1,
                async |_, _, _| {
                    called = true;
                    Ok(STUDY.into())
                },
            )
            .await;
        assert!(!called && result.is_err(), "{command}");
    }
}

struct Apps {
    root: std::path::PathBuf,
    dirs: Vec<std::path::PathBuf>,
}

impl Apps {
    fn new() -> Self {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let dirs = vec![root.join("user"), root.join("system")];
        for dir in &dirs {
            std::fs::create_dir_all(dir).unwrap();
        }
        let apps = Self { root, dirs };
        for name in ["Alpha", "Beta", "Gamma", "Delta"] {
            apps.write(1, name, name, "");
        }
        apps
    }
    fn write(&self, level: usize, id: &str, name: &str, extra: &str) {
        let path = self.dirs[level].join(format!("org.example.{id}.desktop"));
        std::fs::write(
            path,
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec=fake-{id}\n{extra}"),
        )
        .unwrap();
    }
}
impl Drop for Apps {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

#[tokio::test]
async fn skill_launch_only_uses_exact_local_targets_and_binds_saved_identity() {
    let apps = Apps::new();
    let f = Fixture::new();
    let e = Engine {
        dirs: &apps.dirs,
        ..f.engine()
    };
    f.cfg
        .config
        .write()
        .unwrap()
        .actions
        .app_aliases
        .insert("editor".into(), "org.example.Alpha.desktop".into());
    let mut cancel = watch::channel(false).1;
    for cmd in [
        "open editor",
        "buka Alpha lalu buka Beta",
        "open org.example.Alpha then open Beta then open Gamma",
        "open Alpha\nopen Beta\nopen Gamma\nopen Delta",
    ] {
        let card = e
            .open(&format!("/teach work {cmd}"), &mut cancel, offline)
            .await
            .unwrap();
        let Card::Review { steps, .. } = &card else {
            panic!()
        };
        assert_eq!(
            steps.len(),
            1 + cmd.matches("then").count()
                + cmd.matches("lalu").count()
                + cmd.matches('\n').count()
        );
        assert!(steps[0].contains("Alpha") && steps[0].contains("org.example.Alpha.desktop"));
    }
    for cmd in [
        "open fake-Alpha",
        "open Alp",
        "open Alpha then open editor",
        "open Alpha then open Alpha",
        "open Alpha --new-window",
    ] {
        assert!(
            e.open(&format!("/teach work {cmd}"), &mut cancel, offline)
                .await
                .is_err(),
            "{cmd}"
        );
    }
    apps.write(1, "Other", "Alpha", "");
    assert!(
        e.open("/teach work open Alpha", &mut cancel, offline)
            .await
            .is_err()
    );
    let id = review(
        e.open("/teach work open editor", &mut cancel, offline)
            .await
            .unwrap(),
        Choice::Save,
    );
    apps.write(1, "Alpha", "Alpha", "Comment=modified");
    assert!(e.decide(&id, Choice::Save, no_action).await.is_err());
    let id = review(
        e.open("/teach work open editor", &mut cancel, offline)
            .await
            .unwrap(),
        Choice::Save,
    );
    e.decide(&id, Choice::Save, no_action).await.unwrap();
    let row = e.find("work").unwrap().unwrap();
    assert_eq!(row.version, 2);
    assert!(
        !row.raw.contains("fake-Alpha")
            && !row.raw.contains("open editor")
            && !row.raw.contains("/tmp/")
    );
    f.cfg
        .config
        .write()
        .unwrap()
        .actions
        .app_aliases
        .insert("editor".into(), "Beta".into());
    assert!(e.open("/run work", &mut cancel, offline).await.is_err());
}

#[tokio::test]
async fn skill_mixed_teaching_keeps_app_names_out_of_both_adapters() {
    let apps = Apps::new();
    for provider in ["gemini", "openai_compat"] {
        let f = Fixture::new();
        f.cfg.config.write().unwrap().llm.provider = provider.into();
        let e = Engine {
            dirs: &apps.dirs,
            ..f.engine()
        };
        for (command, expected) in [
            (
                "open Alpha then focus 25 minutes then open Beta then timer 25 minutes",
                "2. focus 25 minutes\n4. timer 25 minutes",
            ),
            (
                "buka Alpha lalu fokus 25 menit lalu buka Beta lalu timer 25 menit",
                "2. fokus 25 menit\n4. timer 25 menit",
            ),
        ] {
            let mut calls = 0;
            let mut cancel = watch::channel(false).1;
            let card = e
                .open(
                    &format!("/teach confidential {command}"),
                    &mut cancel,
                    async |cfg, r, c| {
                        calls += 1;
                        assert_eq!(r.messages[0].content, expected);
                        assert!(
                            !r.system_prompt.contains("Alpha") && !r.system_prompt.contains("Beta")
                        );
                        fixture_response(&cfg.llm.provider, "25 m", r, c).await
                    },
                )
                .await
                .unwrap();
            assert_eq!(calls, 1);
            let Card::Review { steps, .. } = card else {
                panic!()
            };
            assert_eq!(steps.len(), 4);
            for (step, want) in steps.iter().zip(["Alpha", "Focus", "Beta", "timer"]) {
                assert!(step.contains(want));
            }
        }
        for raw in [
            STUDY,
            r#"{"steps":[{"action":"launch_app","target":"Gamma","value":null}]}"#,
            r#"{"steps":[]}"#,
        ] {
            assert!(
                e.open(
                    "/teach test open Alpha then timer 5 minutes",
                    &mut watch::channel(false).1,
                    async |_, _, _| Ok(raw.into())
                )
                .await
                .is_err()
            );
        }
    }
}

async fn save_apps(e: &Engine<'_>) {
    let card = e
        .open(
            "/teach study open Alpha then open Beta then open Gamma then open Delta",
            &mut watch::channel(false).1,
            offline,
        )
        .await
        .unwrap();
    e.decide(&review(card, Choice::Save), Choice::Save, no_action)
        .await
        .unwrap();
}

#[tokio::test]
async fn skill_standing_grants_do_not_authorize_any_launch() {
    let apps = Apps::new();
    let f = Fixture::new();
    let e = Engine {
        dirs: &apps.dirs,
        ..f.engine()
    };
    f.cfg
        .config
        .write()
        .unwrap()
        .actions
        .always_allowed_actions
        .push("launch_app".into());
    save_apps(&e).await;
    let id = run_review(&e).await;
    let mut calls = 0;
    let result = e
        .decide(&id, Choice::Run, async |_| {
            calls += 1;
            Ok("sent".into())
        })
        .await;
    assert!(result.is_err() && calls == 0);
}

#[tokio::test]
async fn skill_requires_each_launch_consent_for_one_review_only() {
    let apps = Apps::new();
    let f = Fixture::new();
    let e = Engine {
        dirs: &apps.dirs,
        ..f.engine()
    };
    save_apps(&e).await;
    let id = run_review(&e).await;
    assert!(e.consent("forged", 0, true).is_err());
    assert!(e.consent(&id, 4, true).is_err());
    for step in 0..4 {
        e.consent(&id, step, true).unwrap();
    }
    e.consent(&id, 1, false).unwrap();
    assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
    assert!(e.consent(&id, 1, true).is_err());
    let id = run_review(&e).await;
    for step in 0..4 {
        e.consent(&id, step, true).unwrap();
    }
    e.decide(&id, Choice::Cancel, no_action).await.unwrap();
    let fresh = run_review(&e).await;
    assert!(e.decide(&fresh, Choice::Run, no_action).await.is_err());
    let id = run_review(&e).await;
    f.reviews.0.lock().unwrap().as_mut().unwrap().expires = Instant::now();
    assert!(e.consent(&id, 0, true).is_err());
}

#[tokio::test]
async fn skill_offline_replay_checks_all_pins_before_dispatch_and_each_launch() {
    for change in [
        "hidden",
        "override",
        "rewrite",
        "block",
        "missing",
        "during",
        "policy",
        "third",
        "uncertain",
        "success",
    ] {
        let apps = Apps::new();
        let f = Fixture::new();
        let e = Engine {
            dirs: &apps.dirs,
            ..f.engine()
        };
        save_apps(&e).await;
        f.cfg.config.write().unwrap().llm.provider = "openai_compat".into();
        let restarted = Reviews::default();
        let e = Engine {
            reviews: &restarted,
            ..e
        };
        let id = run_review(&e).await;
        for step in 0..4 {
            e.consent(&id, step, true).unwrap();
        }
        match change {
            "hidden" => apps.write(0, "Gamma", "Gamma", "Hidden=true"),
            "override" => apps.write(0, "Gamma", "Gamma", ""),
            "rewrite" => apps.write(1, "Gamma", "Gamma", "Comment=new"),
            "missing" => {
                std::fs::remove_file(apps.dirs[1].join("org.example.Gamma.desktop")).unwrap()
            }
            "block" => f
                .cfg
                .config
                .write()
                .unwrap()
                .actions
                .blocked_apps
                .push("fake-Gamma".into()),
            _ => {}
        }
        let mut sent = vec![];
        let result = e
            .decide(&id, Choice::Run, async |action| {
                let ValidatedAction::LaunchApp { display_name, .. } = action else {
                    panic!()
                };
                sent.push(display_name);
                if sent.len() == 2 {
                    if change == "during" {
                        apps.write(1, "Gamma", "Gamma", "Comment=new");
                    }
                    if change == "policy" {
                        f.cfg.config.write().unwrap().actions.enabled = false;
                    }
                }
                if sent.len() == 3 {
                    if change == "third" {
                        return Err(Failure::Failed("launch failed".into()));
                    }
                    if change == "uncertain" {
                        return Err(Failure::Uncertain);
                    }
                }
                Ok("Sent a launch request.".into())
            })
            .await;
        match change {
            "during" | "policy" | "third" | "uncertain" => {
                let Card::Result { lines } = result.unwrap() else {
                    panic!()
                };
                assert_eq!(lines.len(), 4);
                assert!(lines[3].contains("Skipped"));
                if change == "uncertain" {
                    assert!(lines[2].contains("Gamma") && !lines[2].contains("Timer"));
                }
                if matches!(change, "during" | "policy") {
                    assert_eq!(sent, ["Alpha", "Beta"]);
                } else {
                    assert_eq!(sent, ["Alpha", "Beta", "Gamma"]);
                }
            }
            "success" => {
                let Card::Result { lines } = result.unwrap() else {
                    panic!()
                };
                assert_eq!(sent, ["Alpha", "Beta", "Gamma", "Delta"]);
                assert!(
                    lines
                        .iter()
                        .all(|l| l.contains("request") && !l.contains("Completed"))
                );
                let row = e.find("study").unwrap().unwrap();
                let delete = review(e.delete_review(&row.id).unwrap(), Choice::Delete);
                e.decide(&delete, Choice::Delete, no_action).await.unwrap();
                assert!(e.find("study").unwrap().is_none());
            }
            _ => assert!(result.is_err() && sent.is_empty(), "{change}"),
        }
        assert!(e.decide(&id, Choice::Run, no_action).await.is_err());
    }
}

#[tokio::test]
async fn skill_mixed_teaching_rejects_swapped_focus_and_timer_steps() {
    let apps = Apps::new();
    let f = Fixture::new();
    let e = Engine {
        dirs: &apps.dirs,
        ..f.engine()
    };
    let mut cancel = watch::channel(false).1;
    let bad = e
        .open(
            "/teach work timer 25 minutes then open Alpha then focus for 25 minutes",
            &mut cancel,
            async |_, _, _| Ok(STUDY.into()),
        )
        .await;
    assert!(bad.is_err());
}
