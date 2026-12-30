use super::*;
use crate::model::{Candidate, Metadata};
use std::{
    fs,
    sync::mpsc::{Receiver, channel},
};

fn game(target: Target) -> Game {
    Game {
        id: uid(),
        entry: Candidate {
            available: true,
            profile: "itch-profile".into(),
            key: "cave".into(),
            data: Metadata {
                target,
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    }
}
fn itch_profile(root: &Path) -> Result<Profile> {
    fs::create_dir(root.join("db"))?;
    let db = crate::sqlite::Db::open(&root.join("db/butler.db"))?;
    db.query(
        "CREATE TABLE caves(id,game_id,upload_id,custom_install_folder)",
        &[],
    )?;
    db.query("CREATE TABLE games(id,title)", &[])?;
    db.query(
        "INSERT INTO caves VALUES('cave',9,8,?)",
        &[root.to_str().unwrap()],
    )?;
    db.query("INSERT INTO games VALUES(9,'Example')", &[])?;
    Ok(Profile {
        id: "itch-profile".into(),
        root: root.into(),
        source: Source::Itch,
        enabled: true,
        scanned: None,
    })
}
fn script(path: &Path, body: &str) -> Result<()> {
    fs::write(path, format!("#!/bin/sh\n{body}\n"))?;
    Ok(fs::set_permissions(
        path,
        fs::Permissions::from_mode(0o700),
    )?)
}
fn recv(rx: &Receiver<Event>) -> Event {
    rx.recv_timeout(Duration::from_secs(5))
        .expect("launch event")
}

#[test]
fn argument_preview_matches_exec_argv() -> Result<()> {
    let input = r#"--mode "two words" 'a;b' '$(command)' '' escaped\ space"#;
    assert_eq!(
        parse_args(input)?,
        [
            "--mode",
            "two words",
            "a;b",
            "$(command)",
            "",
            "escaped space"
        ]
    );
    for bad in [
        "a | b",
        "x && next",
        "a > out",
        "t; t",
        "$HOME/file",
        r#""$(work)""#,
        "*.jpg",
        "'oops",
        "a\nb",
        "a\0b",
        "--opt #comment",
    ] {
        assert!(parse_args(bad).is_err());
    }
    let expected = ["", "--mode", "a'b", "$(literal)", "one two", "~", r"a\b"];
    assert_eq!(parse_args(&shell_words::join(expected))?, expected);
    Ok(())
}

#[test]
fn provider_ids_cannot_supply_commands_or_alter_uri() {
    for target in [
        Target::Steam("1?url=file".into()),
        Target::Steam("0".into()),
        Target::Steam("1234567890123".into()),
        Target::Heroic {
            store: "gog".into(),
            id: "../x".into(),
        },
        Target::Heroic {
            store: "shell".into(),
            id: "42".into(),
        },
        Target::Lutris("+1".into()),
        Target::Itch("42:13&launch".into()),
        Target::Itch("1:2:3".into()),
        Target::Manual {
            exe: "sh".into(),
            args: vec![],
            cwd: None,
        },
        Target::Review("unverified script".into()),
        Target::Unsupported,
    ] {
        assert!(validate(&target).is_err());
    }
}

#[test]
fn handoff_once_per_attempt_and_never_as_a_session() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let profile = itch_profile(dir.path())?;
    let open = dir.path().join("fake-opener");
    script(
        &open,
        r#"test "$#" = 1 || exit 1
printf '%s\n' "$1" >> "$0.uris""#,
    )?;
    let mut launch = Coordinator::default();
    let mut expected = String::new();
    for (target, destination) in [
        (Target::Steam("12".into()), "steam://rungameid/12"),
        (
            Target::Heroic {
                store: "legendary".into(),
                id: "Game-42".into(),
            },
            "heroic://launch/legendary/Game-42",
        ),
        (Target::Lutris("5".into()), "lutris:rungameid/5"),
        (
            Target::Itch("9:8".into()),
            "itch://install?game_id=9&upload_id=8&launch",
        ),
    ] {
        let g = game(target);
        let (tx, rx) = channel();
        let event = launch.start_with(
            &g,
            Some(&profile),
            |_| Ok(true),
            move |e| tx.send(e).unwrap(),
            open.clone(),
            Duration::from_secs(3),
        )?;
        assert_eq!(event.outcome, Outcome::Requested);
        assert!(launch.pending(&g.id));
        assert!(
            launch
                .start_with(
                    &g,
                    Some(&profile),
                    |_| Ok(true),
                    |_| {},
                    open.clone(),
                    Duration::from_secs(3)
                )
                .is_err()
        );
        assert!(!launch.accept(&Event {
            outcome: Outcome::Started,
            ..event.clone()
        }));
        let reply = recv(&rx);
        assert_eq!(reply.game, g.id);
        assert_eq!(reply.attempt, event.attempt);
        assert_eq!(reply.outcome, Outcome::Opened);
        assert!(launch.accept(&reply));
        assert!(!launch.accept(&reply));
        assert!(!launch.pending(&g.id) && !launch.running(&g.id));
        expected.push_str(destination);
        expected.push('\n');
    }
    assert_eq!(fs::read_to_string(open.with_extension("uris"))?, expected);
    Ok(())
}

#[test]
fn failures_and_timeout_release_only_matching_request() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut launch = Coordinator::default();
    let g = game(Target::Steam("3".into()));
    let (tx, rx) = channel();
    let missing = dir.path().join("private-path");
    launch.start_with(
        &g,
        None,
        |_| Ok(true),
        move |e| tx.send(e).unwrap(),
        missing,
        Duration::from_secs(3),
    )?;
    let failure = recv(&rx);
    assert!(matches!(&failure.outcome,Outcome::Failed(s) if !s.contains("private-path")));
    assert!(launch.accept(&failure));
    let (tx, rx) = channel();
    let retry = launch.start_with(
        &g,
        None,
        |_| Ok(true),
        move |e| tx.send(e).unwrap(),
        "/bin/true".into(),
        Duration::ZERO,
    )?;
    assert_ne!(retry.attempt, failure.attempt);
    assert!(!launch.accept(&failure));
    assert!(!launch.accept(&Event {
        game: "other".into(),
        outcome: Outcome::Timeout,
        ..retry
    }));
    assert!(launch.pending(&g.id));
    let timeout = recv(&rx);
    assert_eq!(timeout.outcome, Outcome::Timeout);
    assert!(launch.accept(&timeout));
    assert!(!launch.accept(&Event {
        outcome: Outcome::Opened,
        ..timeout
    }));
    Ok(())
}

#[test]
fn manual_only_counts_the_observed_exit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let exe = dir.path().join("my game");
    script(
        &exe,
        r#"printf '%s\n' "$DRI_PRIME" "$1" "$2" > log
sleep 1.1"#,
    )?;
    let mut g = game(Target::Manual {
        exe,
        args: parse_args(r#""two words" '$(touch not-run)'"#)?,
        cwd: Some(dir.path().into()),
    });
    g.prefs.gpu = true;
    let mut launch = Coordinator::default();
    let (tx, rx) = channel();
    let req = launch.start(&g, move |e| tx.send(e).unwrap())?;
    assert!(!launch.accept(&Event {
        outcome: Outcome::Finished(60),
        ..req.clone()
    }));
    let start = recv(&rx);
    assert_eq!(start.outcome, Outcome::Started);
    assert!(launch.accept(&start));
    assert!(!launch.accept(&start));
    assert!(launch.running(&g.id) && !launch.pending(&g.id));
    assert!(launch.start(&g, |_| {}).is_err());
    let end = recv(&rx);
    assert_eq!(req.attempt, end.attempt);
    assert!(matches!(end.outcome,Outcome::Finished(n) if n>=1));
    assert!(launch.accept(&end));
    assert!(!launch.accept(&end));
    assert!(!launch.running(&g.id));
    assert_eq!(
        fs::read_to_string(dir.path().join("log"))?,
        "1\ntwo words\n$(touch not-run)\n"
    );
    assert!(!dir.path().join("not-run").exists());
    Ok(())
}

/// Exercise the real desktop handoff in a disposable MIME environment.
/// Do not allow a user or system handler, DBus activation or a live portal.
#[test]
#[ignore = "requires xdg-open, gio and update-desktop-database"]
fn native_xdg_handoff() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let profile = itch_profile(root)?;
    for name in ["data/applications", "config", "cache", "empty"] {
        fs::create_dir_all(root.join(name))?;
    }
    script(
        &root.join("receiver"),
        r#"printf '%s' "$1" > "$HOME/received""#,
    )?;
    let opener = root.join("isolated-open");
    script(
        &opener,
        r#"root=$(dirname "$0")
exec env -i PATH=/usr/bin HOME="$root" XDG_CURRENT_DESKTOP=GNOME XDG_DATA_HOME="$root/data" XDG_CONFIG_HOME="$root/config" XDG_CACHE_HOME="$root/cache" XDG_DATA_DIRS="$root/empty" XDG_CONFIG_DIRS="$root/empty" DBUS_SESSION_BUS_ADDRESS="unix:path=$root/no-bus" GIO_USE_VFS=local xdg-open "$1""#,
    )?;
    let schemes =
        ["steam", "heroic", "lutris", "itch"].map(|name| format!("x-scheme-handler/{name}"));
    fs::write(
        root.join("data/applications/cartridges-test.desktop"),
        format!(
            r#"[Desktop Entry]
Name=Test
Type=Application
Exec="{}/receiver" %u
MimeType={};
"#,
            root.display(),
            schemes.join(";")
        ),
    )?;
    fs::write(
        root.join("config/mimeapps.list"),
        format!(
            "[Default Applications]\n{}",
            schemes
                .iter()
                .map(|s| format!("{s}=cartridges-test.desktop\n"))
                .collect::<String>()
        ),
    )?;
    assert!(
        Command::new("update-desktop-database")
            .arg(root.join("data/applications"))
            .status()?
            .success()
    );
    let mut coordinator = Coordinator::default();
    for target in [
        Target::Steam("42".into()),
        Target::Heroic {
            store: "gog".into(),
            id: "13".into(),
        },
        Target::Lutris("27".into()),
        Target::Itch("9:8".into()),
    ] {
        let destination = uri(&target)?;
        let (tx, rx) = channel();
        coordinator.start_with(
            &game(target),
            Some(&profile),
            |_| Ok(true),
            move |e| tx.send(e).unwrap(),
            opener.clone(),
            Duration::from_secs(3),
        )?;
        let reply = recv(&rx);
        assert_eq!(reply.outcome, Outcome::Opened);
        assert!(coordinator.accept(&reply));
        let received = root.join("received");
        let deadline = Instant::now() + Duration::from_secs(3);
        while fs::read_to_string(&received).as_deref().ok() != Some(destination.as_str()) {
            assert!(
                Instant::now() < deadline,
                "Desktop handler did not receive expected URI"
            );
            thread::sleep(Duration::from_millis(10));
        }
        fs::remove_file(received)?;
    }
    Ok(())
}

#[test]
fn itch_never_dispatches_a_missing_or_changed_cave() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let profile = itch_profile(dir.path())?;
    let g = game(Target::Itch("9:8".into()));
    let mut coordinator = Coordinator::default();
    assert!(coordinator.start(&g, |_| {}).is_err());
    let db = crate::sqlite::Db::open(&dir.path().join("db/butler.db"))?;
    for statement in ["UPDATE caves SET upload_id=99", "DELETE FROM caves"] {
        db.query(statement, &[])?;
        let (tx, rx) = channel();
        coordinator.start_with(
            &g,
            Some(&profile),
            |_| Ok(true),
            move |e| tx.send(e).unwrap(),
            "/bin/true".into(),
            Duration::from_secs(3),
        )?;
        let event = recv(&rx);
        assert!(matches!(event.outcome, Outcome::Failed(_)));
        assert!(coordinator.accept(&event));
    }
    Ok(())
}

#[test]
fn failed_reservation_cannot_dispatch_or_leave_a_pending_attempt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let exe = dir.path().join("game");
    script(&exe, "touch marker")?;
    let g = game(Target::Manual {
        exe,
        args: vec![],
        cwd: Some(dir.path().into()),
    });
    let mut launch = Coordinator::default();
    for result in [Ok(false), Err(anyhow::anyhow!("write failed"))] {
        let (tx, rx) = channel();
        let attempt = launch.start_recorded(&g, None, |_| result, move |e| tx.send(e).unwrap());
        assert!(attempt.is_err());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(!launch.pending(&g.id));
        assert!(!dir.path().join("marker").exists());
    }
    Ok(())
}
