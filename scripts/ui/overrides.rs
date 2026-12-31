#[::core::prelude::v1::test]
fn field_overrides() -> Result<()> {
    let root = tempfile::tempdir()?;
    let paths = Paths::for_root(Some(root.path()))?;
    let fixture = PathBuf::from(std::env::var_os("CARTRIDGES_FIXTURE").unwrap());
    let library = paths.data.join("library.sqlite3");
    let db = Library::open_desktop(&library)?;
    fixture::seed(&db, &fixture)?;
    let snap = db.snapshot()?;
    let id = snap.visible(&View::default())[0].clone();
    let order = snap.playlists.clone();
    let cover = fixture.join("cover0.png");
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, Some(fixture), snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    cx.update(|w, _| w.activate_window());
    draw(cx);
    cx.update(|w, c| {
        view.update(c, |app, cx| {
            app.dispatch(Cmd::Edit, w, cx);
            app.set_text(2, "Supergiant".into(), cx);
            app.editor.cover = Some(cover.clone());
            app.dispatch(Cmd::Save, w, cx);
            assert_eq!(app.selected().unwrap().developer(), "Supergiant");
            app.dispatch(Cmd::Edit, w, cx);
        });
    });
    for _ in 0..8 {
        draw(cx);
        std::thread::sleep(Duration::from_millis(12));
    }
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    cx.update(|w, _| w.qa_dump(out.join("field-override").to_str().unwrap()));
    // The reset is a keyboard-accessible control. Dismissing after
    // activation leaves the saved override untouched.
    cx.simulate_keystrokes("tab");
    draw(cx);
    cx.update(|w, c| {
        assert!(matches!(
            c.global::<ui::Controls>().focused_command(w),
            Some(Cmd::ResetField(EditField::Developer))
        ));
    });
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    draw(cx);
    cx.update(|_, c| assert_eq!(view.read(c).text(2, c), "Supergiant Games"));
    cx.simulate_keystrokes("escape");
    draw(cx);
    cx.update(|w, c| {
        view.update(c, |app, cx| -> Result<()> {
            app.dispatch(Cmd::Edit, w, cx);
            assert_eq!(app.text(2, cx), "Supergiant");
            app.set_text(2, String::new(), cx);
            app.dispatch(Cmd::Save, w, cx);
            assert_eq!(app.selected().unwrap().prefs.developer.as_deref(), Some(""));
            app.dispatch(Cmd::Edit, w, cx);
            app.set_text(3, "/bin/true".into(), cx);
            app.set_text(4, "/tmp".into(), cx);
            let mut scans = fixture::scans(app.fixture.as_ref().unwrap(), &app.snap.profiles);
            let hades = scans
                .iter_mut()
                .flat_map(|s| &mut s.entries)
                .find(|e| e.key == "100")
                .unwrap();
            hades.data.title = "Hades Updated".into();
            hades.data.developer = "New source developer".into();
            app.apply_discovery(&scans, false, cx)?;
            assert_eq!(app.text(1, cx), "Hades Updated");
            assert_eq!(app.text(2, cx), "");
            assert_eq!(app.text(3, cx), "/bin/true");
            assert_eq!(
                app.restore_value(EditField::Developer, cx).as_deref(),
                Some("New source developer")
            );
            app.dispatch(Cmd::ResetField(EditField::Developer), w, cx);
            assert_eq!(app.text(2, cx), "New source developer");
            assert_eq!(app.text(4, cx), "/tmp");
            app.dispatch(Cmd::ResetField(EditField::Directory), w, cx);
            assert_eq!(app.text(4, cx), "");
            assert_eq!(app.text(3, cx), "/bin/true");
            app.dispatch(Cmd::Save, w, cx);
            assert!(app.error.is_empty(), "{}", app.error);
            assert!(app.simulated.is_empty());
            Ok(())
        })
    })?;
    let saved = Library::open(&library)?.snapshot()?;
    let g = saved.game(&id).unwrap();
    assert_eq!(g.title(), "Hades Updated");
    assert_eq!(g.developer(), "New source developer");
    assert!(g.prefs.title.is_none() && g.prefs.developer.is_none());
    assert!(g.prefs.favorite);
    assert_eq!(g.prefs.cover.as_ref(), Some(&cover));
    assert_eq!(workflow::command(g.target()), "/bin/true");
    assert_eq!(saved.playlists, order);
    // Restoring the command re-enables the provider handoff without
    // discarding an unsaved title. A later reset restores that title alone.
    cx.update(|w, c| {
        view.update(c, |app, cx| {
            app.dispatch(Cmd::Edit, w, cx);
            app.set_text(1, "Local title".into(), cx);
            app.dispatch(Cmd::ResetField(EditField::Command), w, cx);
            app.dispatch(Cmd::Save, w, cx);
            let g = app.selected().unwrap();
            assert_eq!(g.title(), "Local title");
            assert!(g.prefs.target.is_none());
            assert!(matches!(g.target(), Target::Steam(_)));
            app.dispatch(Cmd::Edit, w, cx);
            app.dispatch(Cmd::ResetField(EditField::Title), w, cx);
            app.dispatch(Cmd::Save, w, cx);
            assert_eq!(app.selected().unwrap().title(), "Hades Updated");
            assert!(app.simulated.is_empty());
        });
    });
    Ok(())
}
