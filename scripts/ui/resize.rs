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
            assert_eq!(app.sidebar_layout.widths, app.paths.widths());
            assert_eq!(app.paths.widths().sidebar_width.unwrap_or(256.), saved);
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
    resize(cx, 1845.);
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
    resize(cx, 1280.);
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
    cx.update(|w, c| {
        assert!(matches!(
            view.read(c).sidebar_layout.focused(w),
            Some(sidebar::Divider::Sidebar)
        ))
    });
    cx.simulate_keystrokes("left");
    check(cx, 384., 384.);
    drag(cx, 384., 256.);
    cx.simulate_mouse_up(at(256.), MouseButton::Left, m);
    check(cx, 256., 256.);

    let details = |cx: &mut VisualTestContext, visible, saved, hidden| {
        draw(cx);
        cx.update(|_, c| {
            let app = view.read(c);
            assert!(app.error.is_empty(), "{}", app.error);
            assert_eq!(app.details_width(), visible);
            let widths = app.paths.widths();
            assert_eq!(widths, app.sidebar_layout.widths);
            assert_eq!(widths.sidebar_width, Some(256.));
            assert_eq!(widths.details_width, saved);
            assert_eq!(widths.details_collapsed, hidden);
            assert_eq!(app.position(), 11);
            assert!(app.simulated.is_empty());
        });
    };
    let key = |cx: &mut VisualTestContext, key| {
        cx.simulate_keystrokes(key);
        draw(cx);
    };
    details(cx, Some(430.), None, false);
    // The right-hand edge uses the opposite drag direction. Resize the
    // grid while the last game is selected, then cancel the preview.
    drag(cx, 852., 748.);
    details(cx, Some(534.), None, false);
    cx.update(|_, c| {
        let app = view.read(c);
        assert_eq!(app.grid.columns, 2);
        let scroll = app.scroll.0.borrow();
        assert!(
            (scroll.base_handle.offset().y + scroll.base_handle.max_offset().height).abs() < px(1.)
        );
    });
    key(cx, "escape");
    cx.simulate_mouse_up(at(748.), MouseButton::Left, m);
    details(cx, Some(430.), None, false);
    drag(cx, 850., 740.);
    details(cx, Some(540.), None, false);
    cx.simulate_mouse_up(at(730.), MouseButton::Left, m);
    details(cx, Some(550.), Some(550.), false);
    key(cx, "right");
    details(cx, Some(534.), Some(534.), false);
    key(cx, "left");
    key(cx, "ctrl-2");
    details(cx, Some(550.), Some(550.), false);
    cx.update(|w, _| w.qa_dump(out.join("details-resized").to_str().unwrap()));
    drag(cx, 730., 1000.);
    details(cx, None, Some(550.), false);
    cx.simulate_mouse_up(at(1000.), MouseButton::Left, m);
    details(cx, None, Some(550.), true);
    key(cx, "ctrl-1");
    details(cx, None, Some(550.), true);
    cx.simulate_mouse_move(point(px(500.), px(76.)), None, m);
    draw(cx);
    cx.update(|w, c| {
        assert_eq!(view.read(c).grid.columns, 6);
        w.qa_dump(out.join("details-hidden").to_str().unwrap());
    });
    check_bounds(&out, "details-hidden", "quad", [1268., 357., 12., 76.]);
    cx.simulate_resize(size(px(1280.), px(480.)));
    draw(cx);
    cx.simulate_click(point(px(1263.), px(104.)), m);
    details(cx, None, Some(550.), true);
    cx.update(|_, c| {
        let scroll = view.read(c).scroll.0.borrow();
        assert!(scroll.base_handle.max_offset().height > px(200.));
        assert!(scroll.base_handle.offset().y.abs() < px(1.));
    });
    resize(cx, 1280.);
    // Focusing Details should not permanently reopen a hidden pane.
    key(cx, "ctrl-d");
    details(cx, Some(550.), Some(550.), true);
    key(cx, "escape");
    details(cx, None, Some(550.), true);
    cx.simulate_click(point(px(1274.), px(390.)), m);
    details(cx, Some(550.), Some(550.), false);
    key(cx, "home");
    details(cx, Some(320.), Some(320.), false);
    key(cx, "right");
    details(cx, None, Some(320.), true);
    key(cx, "left");
    details(cx, Some(320.), Some(320.), false);
    key(cx, "end");
    details(cx, Some(664.), Some(664.), false);
    // A smaller window limits the width but never overwrites the preference.
    resize(cx, 1080.);
    details(cx, Some(464.), Some(664.), false);
    cx.simulate_click(at(616.), m);
    details(cx, Some(464.), Some(664.), false);
    drag(cx, 616., 701.);
    resize(cx, 900.);
    cx.simulate_mouse_up(at(701.), MouseButton::Left, m);
    details(cx, None, Some(664.), false);
    cx.update(|_, c| assert!(!view.read(c).details_handle()));
    resize(cx, 1280.);
    details(cx, Some(664.), Some(664.), false);
    key(cx, "ctrl-b");
    drag(cx, 616., 1100.);
    cx.simulate_mouse_up(at(1100.), MouseButton::Left, m);
    details(cx, None, Some(664.), true);
    // With both panes collapsed all twelve covers fit in two rows.
    cx.simulate_mouse_move(point(px(500.), px(76.)), None, m);
    key(cx, "escape");
    resize(cx, 1120.);
    details(cx, None, Some(664.), true);
    cx.update(|w, _| w.qa_dump(out.join("cover-grid").to_str().unwrap()));
    check_grid(&out, "cover-grid", 6, 92., 170.);
    resize(cx, 1280.);
    drag(cx, 1274., 1234.);
    details(cx, Some(320.), Some(664.), true);
    cx.simulate_mouse_up(at(804.), MouseButton::Left, m);
    details(cx, Some(470.), Some(470.), false);
    // Drag while Details has focus. Canceling keeps it focused and
    // committing the collapse returns to the same selected game.
    key(cx, "ctrl-d");
    drag(cx, 810., 1070.);
    details(cx, None, Some(470.), false);
    key(cx, "escape");
    cx.simulate_mouse_up(at(1070.), MouseButton::Left, m);
    details(cx, Some(470.), Some(470.), false);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Details)));
    drag(cx, 810., 1070.);
    cx.simulate_mouse_up(at(1070.), MouseButton::Left, m);
    details(cx, None, Some(470.), true);
    cx.update(|_, c| assert!(!view.read(c).panel.visible()));
    key(cx, "enter");
    details(cx, Some(470.), Some(470.), false);
    Ok(())
}
