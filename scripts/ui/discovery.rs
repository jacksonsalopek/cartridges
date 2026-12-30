#[::core::prelude::v1::test]
fn search_and_sort() -> Result<()> {
    use gamepad::Button::*;
    let root = tempfile::tempdir()?;
    let paths = Paths::for_root(Some(root.path()))?;
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    let fixture = PathBuf::from(std::env::var_os("CARTRIDGES_FIXTURE").unwrap());
    let library = paths.data.join("library.sqlite3");
    fixture::seed(&Library::open_desktop(&library)?, &fixture)?;
    let db = Library::open_desktop(&library)?;
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, Some(fixture), snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    cx.update(|w, _| w.activate_window());
    draw(cx);
    let tx = cx.update(|_, c| view.read(c).sender.clone());
    let pad = |cx: &mut VisualTestContext, buttons: &[gamepad::Button]| {
        for &b in buttons {
            tx.try_send(Message::Gamepad(b)).unwrap();
            draw(cx);
        }
    };
    let click = |cx: &mut VisualTestContext, x, y| {
        let p = point(px(x), px(y));
        cx.simulate_mouse_move(p, None, Modifiers::default());
        draw(cx);
        cx.simulate_click(p, Modifiers::default());
        draw(cx);
    };
    let capture = |cx: &mut VisualTestContext, name: &str| {
        for _ in 0..6 {
            draw(cx);
            std::thread::sleep(Duration::from_millis(12));
        }
        cx.update(|w, _| w.qa_dump(out.join(name).to_str().unwrap()));
    };
    let check = |cx: &mut VisualTestContext, query: &str, sort: Sort, title: &str| {
        draw(cx);
        cx.update(|_, c| {
            let v = view.read(c);
            assert!(v.simulated.is_empty(), "Browsing launched a game");
            assert!(v.error.is_empty(), "{}", v.error);
            assert_eq!(v.view.query, query);
            assert_eq!(v.view.sort, sort);
            assert_eq!(v.selected().map_or("", Game::title), title);
            assert!(!v.panel.visible());
        });
    };

    // Search for "ha" using only gamepad events. Test space, deletion,
    // accepting a query and restoring the selected game on cancellation.
    pad(
        cx,
        &[
            LeftTrigger,
            Right,
            Right,
            Right,
            Right,
            Right,
            South,
            North,
            West,
        ],
    );
    cx.update(|_, c| assert_eq!(view.read(c).text(0, c), "h"));
    pad(cx, &[Left, Left, Left, Left, Left, South]);
    capture(cx, "controller-search");
    pad(cx, &[Start]);
    check(cx, "ha", Sort::Played, "Hades");
    pad(cx, &[LeftTrigger, Down, South]);
    cx.update(|_, c| assert_eq!(view.read(c).text(0, c), "haz"));
    pad(cx, &[East]);
    check(cx, "ha", Sort::Played, "Hades");
    pad(cx, &[RightTrigger, Down, Down]);
    capture(cx, "controller-sort");
    pad(cx, &[South]);
    check(cx, "ha", Sort::Title, "Hades");
    pad(cx, &[East]);
    check(cx, "", Sort::Title, "Hades");

    // Open with the pointer and dismiss over a cover's Play affordance.
    click(cx, 950., 47.);
    capture(cx, "sort-dropdown");
    check_bounds(&out, "sort-dropdown", "quad", [869., 70., 172., 118.]);
    click(cx, 353., 238.);
    check(cx, "", Sort::Title, "Hades");
    click(cx, 950., 47.);
    click(cx, 915., 93.);
    check(cx, "", Sort::Played, "Hades");
    click(cx, 950., 47.);
    for key in ["enter", "space"] {
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: true,
        });
        draw(cx);
        cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Sort)));
    }
    cx.simulate_keystrokes("down enter");
    draw(cx);
    check(cx, "", Sort::Added, "Hades");
    // The Steam desktop Gamepad preset sends a right click for the left pad.
    let pos = point(px(505.), px(180.));
    cx.simulate_mouse_move(pos, None, Modifiers::default());
    draw(cx);
    cx.simulate_mouse_down(pos, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(pos, MouseButton::Right, Modifiers::default());
    draw(cx);
    cx.update(|_, c| {
        let v = view.read(c);
        assert!(matches!(v.panel, Panel::More));
        assert_eq!(v.selected().unwrap().title(), "Hollow Knight");
    });
    pad(cx, &[East, RightTrigger]);
    cx.simulate_resize(size(px(600.), px(480.)));
    capture(cx, "sort-compact");
    cx.simulate_resize(size(px(360.), px(480.)));
    capture(cx, "sort-mobile");
    check_bounds(&out, "sort-mobile", "quad", [172., 100., 172., 118.]);
    pad(cx, &[Up, East]);
    check(cx, "", Sort::Added, "Hollow Knight");
    pad(cx, &[LeftTrigger]);
    capture(cx, "controller-search-mobile");
    cx.simulate_input("a👩‍🚀");
    draw(cx);
    pad(cx, &[West]);
    cx.update(|_, c| assert_eq!(view.read(c).text(0, c), "a"));
    cx.simulate_keystrokes("escape");
    draw(cx);
    check(cx, "", Sort::Added, "Hollow Knight");
    // A touchpad can pick a key, then hand off to the keyboard. Enter
    // activates the focused Cancel button without accepting the new query.
    pad(cx, &[LeftTrigger]);
    click(cx, 37., 348.);
    cx.update(|_, c| assert_eq!(view.read(c).text(0, c), "a"));
    cx.simulate_keystrokes("tab");
    draw(cx);
    cx.update(|w, c| {
        assert!(matches!(
            c.global::<ui::Controls>().focused_command(w),
            Some(Cmd::Dismiss)
        ));
    });
    cx.simulate_keystrokes("enter");
    draw(cx);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    check(cx, "", Sort::Added, "Hollow Knight");
    // The character grid is reachable by directional controls and clicks.
    // Tab should go directly from Cancel to Delete.
    pad(cx, &[LeftTrigger, South]);
    cx.simulate_keystrokes("tab tab");
    draw(cx);
    cx.update(|w, c| {
        assert!(matches!(
            c.global::<ui::Controls>().focused_command(w),
            Some(Cmd::SearchKey(search_pad::Key::Delete))
        ));
    });
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    draw(cx);
    cx.update(|w, c| {
        let app = view.read(c);
        assert!(app.inputs[0].focus_handle(c).is_focused(w));
        assert!(app.text(0, c).is_empty());
    });
    cx.simulate_input("hol");
    cx.simulate_keystrokes("enter");
    check(cx, "hol", Sort::Added, "Hollow Knight");
    pad(cx, &[East]);
    // A completed query with no matches must clear the previous selection.
    pad(cx, &[LeftTrigger, Down, South, South, LeftTrigger]);
    check(cx, "zz", Sort::Added, "");
    pad(cx, &[South]);
    check(cx, "", Sort::Added, "Hades");
    pad(cx, &[RightShoulder, RightShoulder, RightTrigger]);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.playlist().is_some() && !app.panel.visible());
        assert!(app.simulated.is_empty());
    });
    Ok(())
}
