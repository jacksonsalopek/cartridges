#[::core::prelude::v1::test]
fn source_settings_and_recovery() -> Result<()> {
    use std::fs;
    let root = tempfile::tempdir()?;
    let paths = Paths::for_root(Some(root.path()))?;
    let db = Library::open_desktop(&paths.data.join("library.sqlite3"))?;
    let profiles = Source::STORES.map(|source| Profile {
        id: source.label().into(),
        source,
        enabled: matches!(source, Source::Steam | Source::Lutris),
        root: root.path().join(source.label()),
        scanned: None,
    });
    db.save_sources(&profiles, true)?;
    let steam = profiles[0].root.join("steamapps");
    let lutris = &profiles[2].root;
    let unplugged = root.path().join("detached");
    fs::create_dir_all(&steam)?;
    fs::create_dir_all(lutris)?;
    let write_game = |id: usize| {
        fs::write(
            steam.join(format!("appmanifest_{id}.acf")),
            format!(r#""AppState" {{ "appid" "{id}" "name" "Steam {id}" "StateFlags" "4" }}"#),
        )
    };
    write_game(101)?;
    {
        let source = cartridges::sqlite::Db::open(&lutris.join("pga.db"))?;
        source.query(
            "CREATE TABLE games(id INTEGER, name TEXT, installed INTEGER)",
            &[],
        )?;
        source.query(
            "INSERT INTO games VALUES(1,'Dead Cells',1),(2,'Hyper Light Drifter',1)",
            &[],
        )?;
    }
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, None, snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    cx.update(|w, _| w.activate_window());
    let wait_for = |cx: &mut VisualTestContext, check: &dyn Fn(&Launcher) -> bool| {
        for _ in 0..250 {
            draw(cx);
            if cx.update(|_, c| {
                let app = view.read(c);
                assert!(app.error.is_empty(), "{}", app.error);
                check(app)
            }) {
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        panic!("Source state did not settle");
    };
    let run = |cx: &mut VisualTestContext, cmd| {
        cx.update(|w, c| view.update(c, |app, cx| app.dispatch(cmd, w, cx)));
        wait_for(cx, &|app| {
            !app.manage
                .as_ref()
                .or(app.import.as_ref())
                .is_some_and(|d| d.loading)
        });
    };
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    let capture = |cx: &mut VisualTestContext, name: &str| {
        draw(cx);
        cx.update(|w, _| w.qa_dump(out.join(name).to_str().unwrap()));
    };

    // No manual scan. Startup and an installation written under a watched
    // root both reconcile without opening a dialog or moving selection.
    wait_for(cx, &|app| app.ids.len() == 3);
    let selected = cx.update(|_, c| view.read(c).selected().unwrap().id.clone());
    write_game(102)?;
    write_game(102)?;
    wait_for(cx, &|app| app.ids.len() == 4);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(!app.panel.visible());
        assert_eq!(app.view.sort, Sort::Played);
        assert_eq!(app.view.selected.as_ref(), Some(&selected));
        assert_eq!(app.selected().unwrap().source(), Source::Lutris);
    });

    fs::rename(lutris, &unplugged)?;
    wait_for(cx, &|app| app.needs_reconnect(app.selected().unwrap()));
    run(cx, Cmd::Play(selected.clone()));
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(matches!(app.panel, Panel::ManageSources));
        assert!(!app.busy(&selected));
        assert_eq!(app.ids.len(), 4);
    });
    capture(cx, "manage-sources");
    cx.simulate_resize(size(px(360.), px(480.)));
    capture(cx, "manage-sources-small");
    cx.simulate_resize(size(px(1280.), px(760.)));
    // Change Steam behind the draft's back. A targeted Retry must keep
    // Steam's previous scan and both original Lutris IDs.
    write_game(103)?;
    fs::rename(&unplugged, lutris)?;
    draw(cx);
    cx.simulate_click(point(px(910.), px(566.)), Modifiers::default());
    wait_for(cx, &|app| {
        app.manage
            .as_ref()
            .is_some_and(|draft| draft.reconnected.is_some())
    });
    cx.update(|_, c| {
        let draft = view.read(c).manage.as_ref().unwrap();
        assert_eq!(
            draft.reconnected.as_deref(),
            Some("Lutris reconnected. Both games are available again.")
        );
        assert_eq!(draft.known, 4);
        assert!(draft.choices.is_empty());
    });
    capture(cx, "source-reconnected");
    cx.simulate_keystrokes("ctrl-enter");
    draw(cx);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(!app.panel.visible());
        assert!(!app.needs_reconnect(app.selected().unwrap()));
        assert_eq!(app.view.selected.as_ref(), Some(&selected));
        assert_eq!(app.ids.len(), 4);
    });
    run(cx, Cmd::ManageSources);
    run(cx, Cmd::AutoAdd);
    run(cx, Cmd::Enable("Lutris".into()));
    run(cx, Cmd::Dismiss);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.db.auto_add().unwrap());
        assert!(
            app.snap
                .profiles
                .iter()
                .any(|p| p.id == "Lutris" && p.enabled)
        );
    });
    run(cx, Cmd::ManageSources);
    run(cx, Cmd::AutoAdd);
    run(cx, Cmd::Save);
    cx.update(|_, c| {
        assert!(!view.read(c).db.auto_add().unwrap());
        assert_eq!(view.read(c).ids.len(), 4);
    });
    // The Steam change happened while the watcher was suspended for review.
    // Returning to the launcher must refresh known data with auto-add off.
    run(cx, Cmd::ManageSources);
    fs::write(
        steam.join("appmanifest_101.acf"),
        r#""AppState" { "appid" "101" "name" "Renamed" "StateFlags" "4" }"#,
    )?;
    run(cx, Cmd::Dismiss);
    cx.deactivate_window();
    draw(cx);
    cx.update(|w, _| w.activate_window());
    wait_for(cx, &|app| {
        app.snap.games.iter().any(|g| g.title() == "Renamed")
    });
    cx.update(|_, c| assert_eq!(view.read(c).ids.len(), 4));
    run(cx, Cmd::ManageSources);
    run(cx, Cmd::Import);
    cx.update(|_, c| assert_eq!(view.read(c).import.as_ref().unwrap().count(), 1));
    run(cx, Cmd::Commit);
    cx.update(|_, c| assert_eq!(view.read(c).ids.len(), 5));
    run(cx, Cmd::Undo);
    run(cx, Cmd::ManageSources);
    run(cx, Cmd::AutoAdd);
    run(cx, Cmd::Save);
    run(cx, Cmd::ManageSources);
    run(cx, Cmd::Import);
    cx.update(|_, c| {
        let app = view.read(c);
        let draft = app.import.as_ref().unwrap();
        assert_eq!(app.ids.len(), 4);
        assert_eq!((draft.count(), draft.choices.len()), (0, 1));
    });
    run(cx, Cmd::MarkAll);
    run(cx, Cmd::Commit);
    cx.update(|_, c| assert_eq!(view.read(c).ids.len(), 5));
    Ok(())
}
