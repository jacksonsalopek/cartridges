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
            source: match &target {
                Target::Itch(_) => Source::Itch,
                Target::RetroArch { .. } => Source::RetroArch,
                _ => Source::Manual,
            },
            available: true,
            profile: "itch-profile".into(),
            key: "cave".into(),
            data: Metadata {
                target,
                ..Default::default()
            },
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
    let mut wrong_source = g.clone();
    wrong_source.entry.source = Source::Steam;
    assert!(
        coordinator
            .start_with_profile(&wrong_source, Some(&profile), |_| {})
            .is_err()
    );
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

fn retroarch_fixture(root: &Path, core_name: &str, flatpak: bool) -> Result<Target> {
    fs::create_dir_all(root.join("cores"))?;
    let core = root.join("cores").join(format!("{core_name}_libretro.so"));
    let rom = root.join("My Game;$(ignored).rom");
    fs::write(&core, [])?;
    fs::write(&rom, [])?;
    Ok(Target::RetroArch { core, rom, flatpak })
}

#[test]
fn structural_validation_does_not_authorize_an_untrusted_core() -> Result<()> {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("retroarch");
    let target = retroarch_fixture(&root, "mgba", false)?;
    let Target::RetroArch { core, rom, .. } = &target else {
        unreachable!()
    };
    assert!(retroarch_files(&root, core, rom));
    let config = root.join("retroarch.cfg");
    fs::write(&config, [])?;
    assert!(retroarch_files(&config, core, rom));
    for path in [
        "plain.so",
        "../mgba_libretro.so",
        "/tmp/../mgba_libretro.so",
        "/tmp/.unsafe_libretro.so",
        "/tmp/attack;run_libretro.so",
    ] {
        assert!(
            validate(&Target::RetroArch {
                core: path.into(),
                rom: rom.clone(),
                flatpak: false
            })
            .is_err()
        );
    }
    let arbitrary = tmp.path().join("elsewhere_libretro.so");
    fs::write(&arbitrary, [])?;
    assert!(!retroarch_files(&root, &arbitrary, rom));
    fs::remove_file(core)?;
    assert!(
        validate(&target).is_ok(),
        "missing named core must survive preview"
    );
    assert!(!retroarch_files(&root, core, rom));
    symlink(&arbitrary, core)?;
    assert!(!retroarch_files(&root, core, rom));
    fs::remove_file(core)?;
    fs::remove_dir(root.join("cores"))?;
    symlink(tmp.path(), root.join("cores"))?;
    assert!(!retroarch_files(
        &root,
        &root.join("cores/elsewhere_libretro.so"),
        rom
    ));
    Ok(())
}

#[test]
fn reconfirm_the_current_retroarch_profile_identity_target_and_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let target = retroarch_fixture(tmp.path(), "megadrive", false)?;
    let profile = Profile {
        id: uid(),
        root: tmp.path().into(),
        source: Source::RetroArch,
        enabled: true,
        scanned: None,
    };
    let mut g = game(target.clone());
    g.entry.profile = profile.id.clone();
    let key = g.entry.key.as_str();
    let mut scan = crate::model::Scan {
        profile: profile.clone(),
        entries: vec![g.entry.clone()],
        ..Default::default()
    };
    let mut coordinator = Coordinator::default();
    assert!(coordinator.start(&g, |_| {}).is_err());
    let wrong = Profile {
        id: uid(),
        ..profile.clone()
    };
    assert!(
        coordinator
            .start_with_profile(&g, Some(&wrong), |_| {})
            .is_err()
    );
    assert!(confirm_installation(&target, &profile, key, &scan).is_ok());
    assert!(confirm_installation(&target, &profile, "different", &scan).is_err());
    assert!(confirm_installation(&target, &wrong, key, &scan).is_err());
    let changed = retroarch_fixture(tmp.path(), "another", false)?;
    assert!(confirm_installation(&changed, &profile, key, &scan).is_err());
    scan.entries[0].available = false;
    assert!(confirm_installation(&target, &profile, key, &scan).is_err());
    scan.entries[0].available = true;
    if let Target::RetroArch { rom, .. } = &target {
        fs::remove_file(rom)?;
    }
    assert!(confirm_installation(&target, &profile, key, &scan).is_err());
    Ok(())
}

#[test]
fn desktop_entries_must_be_installed_games_and_flatpak_ids_need_a_matching_deployment() -> Result<()>
{
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir()?;
    let data = dir.path().join("data");
    let apps = data.join("applications");
    fs::create_dir_all(&apps)?;
    let desktop = apps.join("Game Name.desktop");
    let valid = "[Desktop Entry]\nType=Application\nName=Game\nExec=example %U\nCategories=ActionGame;Game;\n";
    fs::write(&desktop, valid)?;
    assert!(desktop_game(&desktop, &data));
    for bad in [
        valid.replace("ActionGame;Game;", "ActionGame;"),
        valid.replace("Application", "Link"),
        valid.replace("Exec=", "DisabledExec="),
        format!("{valid}Hidden=true\n"),
        format!("{valid}Hidden=bad\n"),
        format!("{valid}Hidden=true\nHidden=false\n"),
        format!("{valid}TryExec=/not-installed/example\n"),
    ] {
        fs::write(&desktop, bad)?;
        assert!(!desktop_game(&desktop, &data));
    }
    let outside = dir.path().join("other.desktop");
    fs::write(&outside, valid)?;
    assert!(!desktop_game(&outside, &data));
    fs::remove_file(&desktop)?;
    symlink(&outside, &desktop)?;
    assert!(!desktop_game(&desktop, &data));
    for id in [
        "--command=launcher",
        "a..b",
        "example.game",
        "com.example./Game",
        "com.example.12",
        "com.example.Name:branch",
        "org.example.Game --unsafe",
        "org.example.Game/arch/branch",
    ] {
        assert!(!flatpak_id(id), "{id}");
    }
    let id = "org.example.Test-Game";
    let root = data.join("flatpak");
    let base = root.join("app").join(id);
    let release = base.join("x86_64/stable");
    let deployed = release.join("commit");
    fs::create_dir_all(&deployed)?;
    symlink("x86_64/stable", base.join("current"))?;
    symlink("commit", release.join("active"))?;
    assert!(!deployment(id, &root));
    let meta = deployed.join("metadata");
    fs::write(&meta, "[Application]\nname=org.other.Game\n")?;
    assert!(!deployment(id, &root));
    fs::write(&meta, format!("[Application]\nname={id}\n"))?;
    assert!(deployment(id, &root));
    fs::remove_file(release.join("active"))?;
    let other = dir.path().join("external");
    fs::rename(&deployed, &other)?;
    symlink(other, release.join("active"))?;
    assert!(!deployment(id, &root));
    Ok(())
}

// Use only temporary recorders. PATH is private to each child and no game
// content, desktop file or emulator core in this test is ever executed.
#[test]
fn local_runners_receive_only_the_expected_argv_and_handoffs_never_start_sessions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let desktop = root.join("My Game.desktop");
    let first = retroarch_fixture(root, "rpcs3_launcher", false)?;
    let second = retroarch_fixture(root, "mgba", true)?;
    let third = retroarch_fixture(root, "mgba", false)?;
    let core = root.join("cores/mgba_libretro.so");
    let launcher = root.join("cores/rpcs3_launcher_libretro.so");
    let rom = root.join("My Game;$(ignored).rom");
    for (target, program, expected) in [
        (
            Target::Desktop(desktop.clone()),
            "gio",
            vec![Path::new("launch"), &desktop],
        ),
        (
            Target::Flatpak("org.example.Game".into()),
            "flatpak",
            vec![Path::new("run"), Path::new("org.example.Game")],
        ),
        (first, "retroarch", vec![Path::new("-L"), &launcher, &rom]),
        (
            second,
            "flatpak",
            vec![
                Path::new("run"),
                Path::new(RETROARCH_APP),
                Path::new("-L"),
                &core,
                &rom,
            ],
        ),
        (third, "retroarch", vec![Path::new("-L"), &core, &rom]),
    ] {
        let kind = Evidence::for_target(&target);
        if kind == Evidence::NativeEmulator {
            assert_eq!(expected[1], core);
        } else {
            assert!(!kind.session_possible());
        }
        script(&root.join(program), r#"printf '%s\n' "$@" > argv"#)?;
        let mut command = command_for(target, false, Path::new("never"))?;
        assert_eq!(command.get_program(), program);
        command.current_dir(root).env("PATH", root);
        let events = std::cell::RefCell::new(Vec::new());
        dispatch(
            command,
            kind,
            Instant::now() + Duration::from_secs(2),
            &|e| events.borrow_mut().push(e),
        )?;
        assert_eq!(events.into_inner(), [Outcome::Opened]);
        assert_eq!(
            fs::read_to_string(root.join("argv"))?
                .lines()
                .map(Path::new)
                .collect::<Vec<_>>(),
            expected
        );
    }
    Ok(())
}
