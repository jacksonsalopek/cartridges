#[::core::prelude::v1::test]
fn resize_sidebar_and_details() -> Result<()> {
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
            assert_eq!(app.sidebar_layout.sizes, app.paths.sizes());
            assert_eq!(app.paths.sizes().sidebar_width.unwrap_or(256.), saved);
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
            assert_eq!(app.details_height(), visible);
            let sizes = app.paths.sizes();
            assert_eq!(sizes, app.sidebar_layout.sizes);
            assert_eq!(sizes.sidebar_width, Some(256.));
            assert_eq!(sizes.details_height, saved);
            assert_eq!(sizes.details_collapsed, hidden);
            assert_eq!(app.position(), 11);
            assert!(app.simulated.is_empty());
        });
    };
    let key = |cx: &mut VisualTestContext, key| {
        cx.simulate_keystrokes(key);
        draw(cx);
    };
    let grip = |y| point(px(768.), px(y));
    let pull = |cx: &mut VisualTestContext, from, to| {
        cx.simulate_mouse_move(grip(from), None, m);
        draw(cx);
        cx.simulate_mouse_down(grip(from), MouseButton::Left, m);
        draw(cx);
        cx.simulate_mouse_move(grip(to), MouseButton::Left, m);
        draw(cx);
    };
    details(cx, None, None, true);
    cx.simulate_click(grip(701.), m);
    details(cx, Some(240.), None, false);
    // The last game stays visible while the bottom bar grows, without
    // changing the number of columns or saving a drag preview.
    pull(cx, 461., 417.);
    details(cx, Some(284.), None, false);
    cx.update(|_, c| {
        let app = view.read(c);
        assert_eq!(app.grid.columns, 6);
        let scroll = app.scroll.0.borrow();
        assert!(scroll.base_handle.max_offset().height > px(200.));
        assert!(
            (scroll.base_handle.offset().y + scroll.base_handle.max_offset().height).abs() < px(1.)
        );
    });
    key(cx, "escape");
    cx.simulate_mouse_up(grip(417.), MouseButton::Left, m);
    details(cx, Some(240.), None, false);
    pull(cx, 461., 430.);
    cx.simulate_mouse_up(grip(421.), MouseButton::Left, m);
    details(cx, Some(280.), Some(280.), false);
    key(cx, "down");
    details(cx, Some(264.), Some(264.), false);
    key(cx, "up");
    key(cx, "ctrl-2");
    details(cx, Some(280.), Some(280.), false);
    cx.update(|w, _| w.qa_dump(out.join("details-resized").to_str().unwrap()));
    pull(cx, 421., 600.);
    details(cx, None, Some(280.), false);
    cx.simulate_mouse_up(grip(600.), MouseButton::Left, m);
    details(cx, None, Some(280.), true);
    key(cx, "ctrl-1");
    details(cx, None, Some(280.), true);
    cx.simulate_mouse_move(point(px(500.), px(76.)), None, m);
    draw(cx);
    cx.update(|w, c| {
        assert_eq!(view.read(c).grid.columns, 6);
        w.qa_dump(out.join("details-hidden").to_str().unwrap());
    });
    check_bounds(&out, "details-hidden", "quad", [746., 699., 44., 4.]);
    // The full right edge, including the old handle, belongs to the scrollbar.
    cx.simulate_resize(size(px(1280.), px(480.)));
    draw(cx);
    cx.simulate_click(point(px(1274.), px(104.)), m);
    details(cx, None, Some(280.), true);
    cx.update(|_, c| {
        let scroll = view.read(c).scroll.0.borrow();
        assert!(scroll.base_handle.max_offset().height > px(200.));
        assert!(scroll.base_handle.offset().y.abs() < px(1.));
    });
    resize(cx, 1280.);
    // Focusing Details should not permanently reopen a hidden bar.
    key(cx, "ctrl-d");
    details(cx, Some(280.), Some(280.), true);
    key(cx, "escape");
    details(cx, None, Some(280.), true);
    cx.simulate_click(grip(701.), m);
    details(cx, Some(280.), Some(280.), false);
    key(cx, "home");
    details(cx, Some(144.), Some(144.), false);
    key(cx, "down");
    details(cx, None, Some(144.), true);
    key(cx, "up");
    details(cx, Some(144.), Some(144.), false);
    key(cx, "end");
    details(cx, Some(442.), Some(442.), false);
    // A shorter window limits the height without overwriting the preference.
    cx.simulate_resize(size(px(1280.), px(480.)));
    details(cx, Some(162.), Some(442.), false);
    cx.update(|w, _| w.qa_dump(out.join("short-details").to_str().unwrap()));
    // Seeking in the gallery and scrolling the details are independent.
    cx.simulate_click(point(px(1274.), px(104.)), m);
    details(cx, Some(162.), Some(442.), false);
    cx.simulate_click(point(px(1274.), px(412.)), m);
    draw(cx);
    cx.update(|_, c| {
        let scroll = view.read(c).scroll.0.borrow();
        assert!(scroll.base_handle.offset().y.abs() < px(1.));
        assert!(c.global::<ui::Controls>().detail_scroll.offset().y < px(-20.));
    });
    pull(cx, 259., 270.);
    resize(cx, 900.);
    cx.simulate_mouse_up(grip(270.), MouseButton::Left, m);
    details(cx, None, Some(442.), false);
    cx.update(|_, c| assert!(!view.read(c).can_dock_details()));
    resize(cx, 1280.);
    details(cx, Some(442.), Some(442.), false);
    cx.simulate_click(grip(259.), m);
    details(cx, None, Some(442.), true);
    key(cx, "ctrl-b");
    cx.simulate_mouse_move(point(px(500.), px(76.)), None, m);
    key(cx, "escape");
    resize(cx, 1120.);
    details(cx, None, Some(442.), true);
    cx.update(|w, _| w.qa_dump(out.join("cover-grid").to_str().unwrap()));
    check_grid(&out, "cover-grid", 6, 92., 170.);
    check_bounds(&out, "cover-grid", "quad", [570., 699., 44., 4.]);
    resize(cx, 1280.);
    key(cx, "ctrl-b");
    pull(cx, 701., 661.);
    details(cx, Some(144.), Some(442.), true);
    cx.simulate_mouse_up(grip(471.), MouseButton::Left, m);
    details(cx, Some(230.), Some(230.), false);
    // Canceling a collapse keeps Details focused. Committing it returns
    // to the same game and leaves the handle keyboard-accessible.
    key(cx, "ctrl-d");
    pull(cx, 471., 600.);
    details(cx, None, Some(230.), false);
    key(cx, "escape");
    cx.simulate_mouse_up(grip(600.), MouseButton::Left, m);
    details(cx, Some(230.), Some(230.), false);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Details)));
    pull(cx, 471., 600.);
    cx.simulate_mouse_up(grip(600.), MouseButton::Left, m);
    details(cx, None, Some(230.), true);
    cx.update(|_, c| assert!(!view.read(c).panel.visible()));
    key(cx, "enter");
    details(cx, Some(230.), Some(230.), false);
    key(cx, "space");
    details(cx, None, Some(230.), true);
    Ok(())
}
