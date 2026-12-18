use super::*;
#[test]
fn window_must_be_unique_native_and_identifiable() {
    let client = || Client {
        pid: 7,
        stable_id: "abc12".into(),
        mapped: true,
        xwayland: false,
    };
    assert_eq!(unique_window(&[client()], 7), Some("abc12"));
    assert_eq!(unique_window(&[client(), client()], 7), None);
    assert_eq!(unique_window(&[client()], 8), None);
    assert_eq!(
        unique_window(
            &[Client {
                xwayland: true,
                ..client()
            }],
            7
        ),
        None
    );
    assert_eq!(
        unique_window(
            &[Client {
                stable_id: "a'b".into(),
                ..client()
            }],
            7
        ),
        None
    );
}

#[test]
fn approval_cannot_follow_replacement_or_be_replayed() {
    let apps = LaunchedApps::default();
    let window = WindowTarget {
        pid: 7,
        started: 2,
        stable_id: "abc".into(),
        executable: "demo".into(),
    };
    assert!(apps.consume("demo", &window).is_err());
    apps.entries
        .lock()
        .unwrap()
        .insert("demo".into(), window.clone());
    assert!(
        apps.consume(
            "demo",
            &WindowTarget {
                started: 1,
                ..window.clone()
            }
        )
        .is_err()
    );
    assert!(
        apps.consume(
            "demo",
            &WindowTarget {
                stable_id: "old".into(),
                ..window.clone()
            }
        )
        .is_err()
    );
    assert!(apps.consume("demo", &window).is_ok());
    assert!(apps.consume("demo", &window).is_err());
}

#[test]
fn old_permissions_never_authorize_close() {
    let config = crate::config::ActionsConfig {
        always_allowed_actions: vec!["launch_app".into(), " CLOSE_APP ".into()],
        ..Default::default()
    };
    assert!(config.is_always_allowed("launch_app"));
    assert!(!config.is_always_allowed("close_app"));
}

#[test]
fn gio_reports_a_direct_launch() {
    let path = std::env::temp_dir().join(format!("{}.desktop", uuid::Uuid::new_v4()));
    fs::write(
        &path,
        "[Desktop Entry]\nType=Application\nName=Test\nExec=/usr/bin/sleep 1\n",
    )
    .unwrap();
    let result = launch(&path, None);
    fs::remove_file(path).unwrap();
    assert!(result.unwrap().is_some());
}

// Run only on an empty, isolated Hyprland desktop with a private D-Bus session.
#[tokio::test]
#[ignore = "requires isolated Hyprland and zenity"]
async fn close_only_the_confirmed_test_window() {
    assert_eq!(std::env::var("CLAUDIA_ISOLATED_TEST").as_deref(), Ok("1"));
    let clients = || async {
        let raw = crate::overlay::run_hyprctl(&["clients", "-j"])
            .await
            .unwrap();
        serde_json::from_str::<Vec<Client>>(&raw).unwrap()
    };
    assert!(clients().await.is_empty());
    let path = std::env::temp_dir().join(format!("{}.desktop", uuid::Uuid::new_v4()));
    fs::write(&path, "[Desktop Entry]\nType=Application\nName=Test\nExec=/usr/bin/zenity --info --text=Target --timeout=12\n").unwrap();
    let apps = LaunchedApps::default();
    apps.open("test".into(), "Test".into(), path.clone(), "zenity".into(), None)
        .await
        .unwrap();
    fs::remove_file(path).unwrap();
    let target = apps.target("test", "zenity").await.unwrap();
    let mut other = tokio::process::Command::new("/usr/bin/zenity")
        .args(["--info", "--text=Other", "--timeout=12"])
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let other_pid = other.id().unwrap();
    for _ in 0..30 {
        if unique_window(&clients().await, other_pid).is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(unique_window(&clients().await, other_pid).is_some());
    apps.close("test", target.clone()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let remaining = clients().await;
    assert!(unique_window(&remaining, other_pid).is_some());
    assert!(!remaining.iter().any(|c| c.pid == i64::from(target.pid)));
    assert!(other.try_wait().unwrap().is_none());
    assert!(apps.close("test", target).await.is_err());
}

#[tokio::test]
#[ignore = "requires isolated Hyprland and Chromium"]
async fn browser_handoff_cannot_claim_an_existing_window() {
    assert_eq!(std::env::var("CLAUDIA_ISOLATED_TEST").as_deref(), Ok("1"));
    let temp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&temp).unwrap();
    let profile = format!("--user-data-dir={}", temp.display());
    let flags = [
        "--ozone-platform=wayland",
        "--no-first-run",
        "--disable-background-networking",
        "--disable-sync",
        "--disable-default-apps",
        "--password-store=basic",
        "--disable-gpu",
        &profile,
    ];
    let mut browser = tokio::process::Command::new("/usr/lib/chromium/chromium")
        .args(flags)
        .arg("about:blank")
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pid = browser.id().unwrap();
    let visible = || async {
        let raw = crate::overlay::run_hyprctl(&["clients", "-j"])
            .await
            .unwrap();
        let clients = serde_json::from_str::<Vec<Client>>(&raw).unwrap();
        unique_window(&clients, pid).map(str::to_owned)
    };
    for _ in 0..80 {
        if visible().await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let original = visible().await.expect("missing test browser");
    let path = temp.join("test.desktop");
    fs::write(&path, format!("[Desktop Entry]\nType=Application\nName=Chromium\nExec=/usr/lib/chromium/chromium {} about:blank\n",flags.join(" "))).unwrap();
    let apps = LaunchedApps::default();
    apps.open("test".into(), "Chromium".into(), path, "chromium".into(), None)
        .await
        .unwrap();
    assert!(apps.target("test", "chromium").await.is_err());
    assert_eq!(visible().await, Some(original));
    assert!(browser.try_wait().unwrap().is_none());
    browser.kill().await.unwrap();
    // Chromium helpers can finish writing the disposable profile after the
    // browser exits. Rename it first so late writes cannot race the traversal.
    let retired = temp.with_extension("retired");
    fs::rename(&temp, &retired).unwrap();
    for _ in 0..20 {
        match fs::remove_dir_all(&retired) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(e) => panic!("Test profile cleanup failed: {e}"),
        }
    }
    fs::remove_dir_all(retired).unwrap();
}

#[test]
fn skill_launch_rechecks_the_pin_at_gio_handoff() {
    let path = std::env::temp_dir().join(format!("{}.desktop", uuid::Uuid::new_v4()));
    fs::write(&path, "[Desktop Entry]\nType=Application\nName=Fixture\nExec=/usr/bin/true\n").unwrap();
    let outcome = launch(&path, Some("stale fingerprint"));
    fs::remove_file(path).unwrap();
    assert!(outcome.is_err());
}
