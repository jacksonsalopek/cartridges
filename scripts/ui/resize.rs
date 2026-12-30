#[::core::prelude::v1::test]
fn resize_sidebar() -> Result<()> {
    let root = tempfile::tempdir()?;
    let paths = Paths::for_root(Some(root.path()))?;
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    let fixture = PathBuf::from(std::env::var_os("CARTRIDGES_FIXTURE").unwrap());
    let db = Library::open_desktop(&paths.data.join("library.sqlite3"))?;
    fixture::seed(&db, &fixture)?;
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, Some(fixture), snap, w, cx));
    cx.update(|w, _| w.activate_window());
    let resize = |cx: &mut VisualTestContext, width| {
        cx.simulate_resize(size(px(width), px(760.)));
        draw(cx);
    };
    let check = |cx: &mut VisualTestContext, visible, saved| {
        draw(cx);
        cx.update(|_, c| {
            let app = view.read(c);
            assert!(app.error.is_empty(), "{}", app.error);
            assert_eq!(app.sidebar_space(), visible);
            assert_eq!(app.sidebar_layout.preferred, saved);
            assert_eq!(app.paths.sidebar_width(), saved);
            assert_eq!(app.position(), 11);
            assert!(app.simulated.is_empty());
        });
    };
    let at = |x| point(px(x), px(306.));
    let m = Modifiers::default();
    let drag = |cx: &mut VisualTestContext, from, to| {
        cx.simulate_mouse_move(at(from), None, m);
        draw(cx);
        cx.simulate_mouse_down(at(from), MouseButton::Left, m);
        draw(cx);
        cx.simulate_mouse_move(at(to), MouseButton::Left, m);
        draw(cx);
    };
    resize(cx, 1280.);
    cx.simulate_keystrokes("down down");
    check(cx, 256., 256.);
    // Grab two pixels inside the seam. Keep the last game visible as a new
    // grid row is added, without persisting the preview.
    drag(cx, 254., 338.);
    check(cx, 340., 256.);
    cx.update(|w, c| {
        let app = view.read(c);
        assert_eq!(app.grid.columns, 5);
        let scroll = app.scroll.0.borrow();
        assert!(scroll.base_handle.max_offset().height > px(200.));
        assert!(
            (scroll.base_handle.offset().y + scroll.base_handle.max_offset().height).abs() < px(1.)
        );
        w.qa_dump(out.join("sidebar-drag").to_str().unwrap());
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(at(338.), MouseButton::Left, m);
    check(cx, 256., 256.);
    drag(cx, 256., 341.);
    cx.simulate_mouse_move(at(341.), None, m);
    check(cx, 256., 256.);
    drag(cx, 256., 328.);
    cx.simulate_mouse_up(at(334.), MouseButton::Left, m);
    check(cx, 334., 334.);
    cx.simulate_keystrokes("left");
    check(cx, 318., 318.);
    cx.simulate_keystrokes("home");
    check(cx, 200., 200.);
    cx.simulate_keystrokes("right");
    check(cx, 216., 216.);
    cx.simulate_keystrokes("end");
    check(cx, 400., 400.);

    // Clamping and a no-motion click must preserve the wider preference.
    resize(cx, 1080.);
    check(cx, 360., 400.);
    cx.simulate_click(at(360.), m);
    check(cx, 360., 400.);
    cx.simulate_keystrokes("ctrl-2");
    check(cx, 360., 400.);
    cx.update(|w, _| w.qa_dump(out.join("sidebar-list").to_str().unwrap()));
    cx.simulate_keystrokes("ctrl-1");
    drag(cx, 360., 224.);
    cx.simulate_keystrokes("ctrl-b");
    cx.simulate_mouse_up(at(224.), MouseButton::Left, m);
    check(cx, 64., 400.);
    cx.simulate_keystrokes("ctrl-b");
    check(cx, 360., 400.);
    drag(cx, 360., 300.);
    resize(cx, 900.);
    cx.simulate_mouse_up(at(300.), MouseButton::Left, m);
    check(cx, 64., 400.);
    cx.simulate_keystrokes("ctrl-b");
    check(cx, 64., 400.);
    cx.update(|_, c| assert!(view.read(c).drawer));
    resize(cx, 360.);
    check(cx, 0., 400.);
    resize(cx, 1280.);
    check(cx, 400., 400.);
    cx.simulate_keystrokes("shift-tab");
    draw(cx);
    cx.update(|w, c| assert!(view.read(c).sidebar_layout.focus.is_focused(w)));
    cx.simulate_keystrokes("left");
    check(cx, 384., 384.);
    Ok(())
}
