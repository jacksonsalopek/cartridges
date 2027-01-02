// Compiled only in the headless integration project by scripts/test-ui.sh.
use super::*;

include!("resize.rs");
include!("discovery.rs");
include!("source_settings.rs");
include!("overrides.rs");

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|w, c| w.draw(c).clear());
    cx.run_until_parked();
}

fn advance_bar(cx: &mut VisualTestContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    draw(cx);
}

fn check_bounds(out: &std::path::Path, name: &str, kind: &str, rect: [f32; 4]) {
    let scale: f32 = std::env::var("QA_SCALE").unwrap().parse().unwrap();
    let log = std::fs::read_to_string(out.join(format!("{name}.txt"))).unwrap();
    let present = log.lines().any(|line| {
        if !line.starts_with(kind) {
            return false;
        }
        let (_, clip) = line.split_once(" clip ").unwrap();
        clip.split_whitespace().zip(rect).all(|(actual, expected)| {
            (actual.parse::<f32>().unwrap() - (expected * scale).round()).abs() <= 1.01
        })
    });
    assert!(present, "Missing {kind} in {name} at {rect:?}");
}

fn check_footer(out: &std::path::Path, name: &str, sidebar: f32, width: f32, height: f32) {
    let top = height - 64.;
    check_bounds(out, name, "quad", [0., top, sidebar, 1.]);
    check_bounds(out, name, "quad", [sidebar, top, width - sidebar, 64.]);
    check_toggle(out, name, height - 47.5);
}

fn check_toggle(out: &std::path::Path, name: &str, top: f32) {
    // Both the hit area and arrow stay centered on the 64 px rail.
    check_bounds(out, name, "quad", [16., top, 32., 32.]);
    check_bounds(out, name, "image", [24., top + 8., 16., 16.]);
}

// Check the painted and clipped bounds, including integer device-pixel
// rounding. A column count alone would miss clipping and lost source icons.
fn check_grid(out: &std::path::Path, name: &str, columns: usize, start: f32, pitch: f32) {
    for i in 0..(columns * 2).min(12) {
        let x = start + pitch * (i % columns) as f32;
        let y = 126. + 287. * (i / columns) as f32;
        for (kind, rect) in [
            ("quad", [x, y, 150., 225.]),
            ("image", [x, y + 236., 13., 13.]),
        ] {
            check_bounds(out, name, kind, rect);
        }
    }
}

#[::core::prelude::v1::test]
fn desktop_flows() -> Result<()> {
    let paths = Paths::for_root(None)?;
    assert!(
        paths
            .data
            .starts_with(std::env::current_dir()?.join("scratch"))
    );
    let fixture = PathBuf::from(std::env::var_os("CARTRIDGES_FIXTURE").unwrap());
    let path = paths.data.join("library.sqlite3");
    let has_cover = fixture.join("cover0.png").is_file();
    let db = Library::open_desktop(&path)?;
    fixture::seed(&db, &fixture)?;
    drop(db);
    let db = Library::open_desktop(&path)?;
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, Some(fixture), snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    let capture = |cx: &mut VisualTestContext, name: &str| {
        for _ in 0..10 {
            draw(cx);
            std::thread::sleep(Duration::from_millis(12))
        }
        draw(cx);
        cx.update(|w, _| w.qa_dump(out.join(name).to_str().unwrap()));
    };
    let check = |cx: &mut VisualTestContext, count, columns, title: &str| {
        draw(cx);
        cx.update(|_, app| {
            let state = view.read(app);
            assert!(state.error.is_empty(), "{}", state.error);
            assert_eq!((state.ids.len(), state.library_columns()), (count, columns));
            assert_eq!(state.selected().map_or("", Game::title), title);
        });
    };
    let click = |cx: &mut VisualTestContext, x, y| {
        let point = point(px(x), px(y));
        cx.simulate_mouse_move(point, None, Modifiers::default());
        draw(cx);
        cx.simulate_click(point, Modifiers::default());
        draw(cx);
    };
    let scroll = |cx: &mut VisualTestContext| {
        cx.update(|_, app| {
            let state = view.read(app).scroll.0.borrow();
            (
                f32::from(state.base_handle.offset().y),
                f32::from(state.base_handle.max_offset().height),
            )
        })
    };
    let key = |cx: &mut VisualTestContext, keys: &str| {
        for k in keys.split_whitespace() {
            cx.simulate_keystrokes(k);
            draw(cx)
        }
    };

    check(cx, 12, 6, "Hades");
    capture(cx, "expanded");
    check_footer(&out, "expanded", 256., 1280., 760.);
    check_grid(&out, "expanded", 6, 278., 166.);
    check_bounds(&out, "expanded", "quad", [746., 699., 44., 4.]);
    // Opening the bar keeps the same six columns and fixed Play row.
    click(cx, 768., 701.);
    advance_bar(cx, 100);
    capture(cx, "details-opening");
    check_bounds(&out, "details-opening", "quad", [746., 595., 44., 4.]);
    check_bounds(&out, "details-opening", "quad", [1146., 712., 112., 34.]);
    // Reversing partway through continues from the painted handle position.
    key(cx, "enter");
    advance_bar(cx, 50);
    cx.update(|_, c| assert_eq!(view.read(c).gallery_height, 727.));
    key(cx, "space");
    advance_bar(cx, 150);
    cx.simulate_mouse_move(point(px(500.), px(76.)), None, Modifiers::default());
    key(cx, "escape");
    check(cx, 12, 6, "Hades");
    capture(cx, "expanded-details");
    check_bounds(&out, "expanded-details", "quad", [256., 488., 1024., 272.]);
    check_bounds(&out, "expanded-details", "quad", [278., 509., 112., 168.]);
    check_bounds(&out, "expanded-details", "quad", [746., 491., 44., 4.]);
    check_bounds(&out, "expanded-details", "quad", [1146., 712., 112., 34.]);
    if has_cover {
        check_bounds(&out, "expanded-details", "image", [256., 489., 1024., 271.]);
        // Sample the same blank corner of the action row at each stage of
        // the reveal. A separate opaque footer would hide the tint here.
        let sample = |name: &str| -> Result<_> {
            let image = image::open(out.join(format!("{name}.png")))?.to_rgb8();
            let scale: f32 = std::env::var("QA_SCALE")?.parse()?;
            Ok(image
                .get_pixel((265. * scale) as u32, image.height() - 2)
                .0
                .map(i16::from))
        };
        let (start, mid, end) = (
            sample("expanded")?,
            sample("details-opening")?,
            sample("expanded-details")?,
        );
        assert_ne!(start, end);
        for i in 0..3 {
            assert!((2 * mid[i] - start[i] - end[i]).abs() <= 2);
        }
    }
    key(cx, "ctrl-2");
    check(cx, 12, 1, "Hades");
    capture(cx, "desktop-list");
    for name in ["expanded-details", "desktop-list"] {
        check_bounds(&out, name, "quad", [1271., 106., 4., 242.]);
    }
    click(cx, 768., 493.);
    advance_bar(cx, 200);
    key(cx, "escape ctrl-1");
    // A narrow window keeps the same grip and fixed action row. The
    // expanded content stacks vertically, with its own scroll position.
    cx.simulate_resize(size(px(390.), px(730.)));
    check(cx, 12, 2, "Hades");
    capture(cx, "phone-collapsed");
    check_bounds(&out, "phone-collapsed", "quad", [173., 669., 44., 4.]);
    click(cx, 195., 671.);
    advance_bar(cx, 200);
    key(cx, "escape");
    capture(cx, "phone-details");
    check_bounds(&out, "phone-details", "quad", [173., 509., 44., 4.]);
    check_bounds(&out, "phone-details", "quad", [0., 506., 390., 224.]);
    check_bounds(&out, "phone-details", "quad", [16., 527., 80., 120.]);
    if has_cover {
        check_bounds(&out, "phone-details", "image", [0., 507., 390., 223.]);
    }
    cx.update(|_, c| {
        let app = view.read(c);
        assert_eq!(app.details_height(), Some(160.));
        assert!(!app.panel.visible());
        assert!(c.global::<ui::Controls>().detail_scroll.max_offset().height > px(0.));
    });
    let m = Modifiers::default();
    cx.simulate_mouse_down(point(px(195.), px(511.)), MouseButton::Left, m);
    draw(cx);
    cx.simulate_mouse_move(point(px(195.), px(379.)), MouseButton::Left, m);
    draw(cx);
    cx.update(|_, c| assert_eq!(view.read(c).details_height(), Some(292.)));
    key(cx, "escape");
    cx.simulate_mouse_up(point(px(195.), px(379.)), MouseButton::Left, m);
    draw(cx);
    cx.update(|_, c| assert_eq!(view.read(c).details_height(), Some(160.)));
    click(cx, 383., 661.);
    capture(cx, "phone-settings");
    cx.update(|_, c| assert!(c.global::<ui::Controls>().detail_scroll.offset().y < px(0.)));
    click(cx, 383., 523.);
    // Keyboard focus must reveal the Edit action even if it starts below the fold.
    for _ in 0..10 {
        key(cx, "shift-tab");
        if cx.update(|w, c| view.read(c).detail_content_focus.contains_focused(w, c)) {
            break;
        }
    }
    cx.update(|w, c| {
        let controls = c.global::<ui::Controls>();
        assert!(matches!(controls.focused_command(w), Some(Cmd::Edit)));
        assert!(controls.detail_scroll.offset().y < px(0.));
    });
    key(cx, "enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    draw(cx);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Editor)));
    key(cx, "escape");
    click(cx, 383., 523.);
    key(cx, "ctrl-2");
    cx.simulate_resize(size(px(360.), px(480.)));
    capture(cx, "minimum-details");
    check_bounds(&out, "minimum-details", "quad", [158., 259., 44., 4.]);
    cx.update(|_, c| assert_eq!(view.read(c).details_height(), Some(160.)));
    click(cx, 180., 261.);
    advance_bar(cx, 200);
    check(cx, 12, 1, "Hades");
    cx.update(|_, c| assert!(view.read(c).details_height().is_none()));
    key(cx, "escape ctrl-1");
    cx.simulate_resize(size(px(1845.), px(760.)));
    check(cx, 12, 9, "Hades");
    capture(cx, "wide-expanded");
    check_grid(&out, "wide-expanded", 9, 295.5, 170.);
    if has_cover {
        let log = std::fs::read_to_string(out.join("wide-expanded.txt"))?;
        let scale: f32 = std::env::var("QA_SCALE")?.parse()?;
        let clipped = log
            .lines()
            .filter(|line| {
                line.starts_with("image ")
                    && line.contains(&format!(" radius {} clip ", 6. * scale))
            })
            .count();
        assert_eq!(
            clipped, 12,
            "All twelve image sprites must have rounded corners"
        );
    }
    // Click twice at the same spot, just inside the toggle's right edge.
    click(cx, 46., 728.);
    check(cx, 12, 10, "Hades");
    capture(cx, "wide-collapsed");
    check_grid(&out, "wide-collapsed", 10, 114.5, 170.);
    click(cx, 46., 728.);
    cx.simulate_resize(size(px(1280.), px(760.)));
    check(cx, 12, 6, "Hades");
    cx.update(|_, c| {
        view.update(c, |state, cx| {
            assert!(state.activity().is_none());
            state.friends = fixture::friends(state.fixture.as_deref().unwrap(), cx);
            let activity = state.activity().unwrap();
            assert_eq!((activity.matches.len(), activity.others.len()), (2, 2));
            cx.notify();
        });
    });
    capture(cx, "with-friends");
    click(cx, 850., 729.);
    cx.update(|_, c| assert!(view.read(c).friends_open.is_some()));
    capture(cx, "friends");
    cx.update(|_, c| {
        if view
            .read(c)
            .fixture
            .as_ref()
            .unwrap()
            .join("avatar-0.png")
            .is_file()
        {
            assert!(ImageSource::qa_cached_images(c) > 0);
        }
    });
    key(cx, "escape");
    cx.update(|_, c| assert!(view.read(c).friends_open.is_none()));
    click(cx, 850., 729.);
    cx.update(|w, _| w.activate_window());
    draw(cx);
    cx.update(|w, c| {
        view.update(c, |app, cx| {
            assert!(app.friends_open.is_some());
            app.controller_input(gamepad::Button::South, w, cx);
            assert!(app.friends_open.is_none());
            assert!(
                app.simulated.is_empty(),
                "Dismissing friends launched a game"
            );
        })
    });
    key(cx, "ctrl-e");
    capture(cx, "edit");
    key(cx, "escape");
    key(cx, "ctrl-b");
    check(cx, 12, 7, "Hades");
    capture(cx, "collapsed");
    check_footer(&out, "collapsed", 64., 1280., 760.);
    check_grid(&out, "collapsed", 7, 87., 170.);
    click(cx, 32., 232.);
    check(cx, 12, 6, "Hades");
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(!app.panel.visible() && !app.rail && !app.paths.view().collapsed);
        assert_eq!(app.view.scope, Scope::All);
    });
    capture(cx, "rail-playlists");
    key(cx, "ctrl-b tab tab tab tab");
    cx.update(|w, c| {
        assert!(matches!(
            c.global::<ui::Controls>().focused_command(w),
            Some(Cmd::Playlists)
        ));
    });
    key(cx, "enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    draw(cx);
    cx.update(|w, c| {
        assert!(matches!(
            c.global::<ui::Controls>().focused_command(w),
            Some(Cmd::Scope(Scope::Playlist(id))) if id == view.read(c).snap.playlists[0].id
        ));
    });
    key(cx, "down");
    check(cx, 12, 6, "Hades");
    cx.update(|w, c| {
        assert!(matches!(
            c.global::<ui::Controls>().focused_command(w),
            Some(Cmd::Scope(Scope::Playlist(id))) if id == view.read(c).snap.playlists[1].id
        ));
    });
    key(cx, "ctrl-b");
    cx.simulate_mouse_move(point(px(501.), px(237.)), None, Modifiers::default());
    capture(cx, "hover");
    click(cx, 501., 237.);
    click(cx, 501., 237.);
    check(cx, 12, 7, "Hades");
    cx.update(|w, c| {
        let state = view.read(c);
        assert!(state.focus.is_focused(w));
        assert_eq!(state.simulated.len(), 1);
        assert_eq!(
            state.snap.game(&state.simulated[0]).unwrap().title(),
            "Firewatch"
        );
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    key(cx, "ctrl-b ctrl-k");
    cx.simulate_input("hades");
    key(cx, "enter ctrl-2");
    check(cx, 1, 1, "Hades");
    key(cx, "ctrl-h");
    check(cx, 0, 1, "");
    key(cx, "ctrl-d");
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.details_height().is_none() && !app.panel.visible());
    });
    click(cx, 83., 212.);
    check(cx, 1, 1, "Hades");
    key(cx, "ctrl-h escape");
    check(cx, 2, 1, "Hidden A");
    click(cx, 92., 128.);
    check(cx, 12, 1, "Hades");
    click(cx, 768., 701.);
    advance_bar(cx, 200);
    key(cx, "escape");
    capture(cx, "details");
    key(cx, "ctrl-1");
    check(cx, 12, 6, "Hades");
    capture(cx, "grid-details");
    let pane = |name: &str| -> Result<_> {
        let scale: f32 = std::env::var("QA_SCALE")?.parse()?;
        let [x, y, w, h] = [256., 488., 1024., 272.].map(|v| (v * scale).round() as u32);
        Ok(image::open(out.join(format!("{name}.png")))?
            .crop_imm(x, y, w, h)
            .to_rgb8())
    };
    assert!(
        pane("details")? == pane("grid-details")?,
        "Details changed between Grid and List"
    );
    // Keep the same selection and scroll position when the focused pane
    // turns into a dialog, then start each new game at the top.
    let details_offset = |cx: &mut VisualTestContext| {
        cx.update(|_, c| {
            assert!(matches!(view.read(c).panel, Panel::Details));
            c.global::<ui::Controls>().detail_scroll.offset().y
        })
    };
    key(cx, "ctrl-d");
    cx.simulate_resize(size(px(720.), px(480.)));
    capture(cx, "narrow-details");
    check_bounds(&out, "narrow-details", "quad", [90., 73., 540., 394.]);
    assert_eq!(details_offset(cx), px(0.));
    key(cx, "down");
    assert_eq!(details_offset(cx), px(-56.));
    key(cx, "escape ctrl-2 ctrl-d");
    check(cx, 12, 1, "Hades");
    assert_eq!(details_offset(cx), px(-56.));
    cx.simulate_resize(size(px(360.), px(480.)));
    draw(cx);
    key(cx, "up tab tab");
    cx.update(|w, c| {
        let controls = c.global::<ui::Controls>();
        assert!(matches!(controls.focused_command(w), Some(Cmd::Edit)));
        assert!(controls.detail_scroll.offset().y < px(0.));
    });
    key(cx, "escape down ctrl-d");
    check(cx, 12, 1, "Hollow Knight");
    assert_eq!(details_offset(cx), px(0.));
    key(cx, "escape up ctrl-1");
    cx.simulate_resize(size(px(1019.), px(480.)));
    check(cx, 12, 5, "Hades");
    cx.update(|_, c| assert_eq!(view.read(c).details_height(), Some(162.)));
    cx.simulate_resize(size(px(1020.), px(480.)));
    check(cx, 12, 5, "Hades");
    cx.update(|_, c| assert_eq!(view.read(c).details_height(), Some(162.)));
    cx.simulate_resize(size(px(1280.), px(760.)));
    check(cx, 12, 6, "Hades");
    click(cx, 768., 493.);
    advance_bar(cx, 200);
    key(cx, "escape");
    key(cx, "ctrl-p");
    capture(cx, "membership");
    key(cx, "down space ctrl-enter");
    cx.update(|_, app| {
        let state = view.read(app);
        let quick = state
            .snap
            .playlists
            .iter()
            .find(|p| p.name == "Quick Sessions")
            .unwrap();
        assert_eq!(quick.games.len(), 5);
        assert_eq!(quick.games.last(), state.view.selected.as_ref());
    });
    click(cx, 80., 310.);
    check(cx, 7, 1, "Hades");
    capture(cx, "playlist");
    click(cx, 1190., 45.);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Picker(Some(_)))));
    capture(cx, "edit-games");
    key(cx, "space escape");
    check(cx, 7, 1, "Hades");
    key(cx, "down alt-up");
    check(cx, 7, 1, "Hollow Knight");
    cx.update(|_, c| assert_eq!(view.read(c).position(), 0));
    cx.update(|_, c| assert_eq!(view.read(c).activity().unwrap().matches.len(), 1));
    cx.simulate_mouse_move(point(px(500.), px(76.)), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_secs(901));
    draw(cx);
    cx.update(|_, c| {
        assert!(view.read(c).activity().is_none());
        assert_eq!(ImageSource::qa_cached_images(c), 0);
    });
    capture(cx, "playlist-reordered");
    key(cx, "ctrl-i");
    capture(cx, "import");
    check_footer(&out, "import", 256., 1280., 760.);
    cx.update(|_, c| {
        let scan = view.read(c).import.as_ref().unwrap();
        assert_eq!((scan.known, scan.count()), (12, 6));
    });
    key(cx, "ctrl-enter");
    check(cx, 18, 6, "Balatro");
    capture(cx, "imported");
    cx.simulate_resize(size(px(600.), px(480.)));
    capture(cx, "imported-narrow");
    cx.simulate_resize(size(px(360.), px(480.)));
    cx.executor().advance_clock(Duration::from_secs(5));
    capture(cx, "imported-minimum");
    cx.update(|_, c| {
        let state = view.read(c);
        assert!(state.db.can_undo() && state.status.is_empty());
        assert_eq!(ui::elapsed(state.selected().unwrap()), "Never played");
    });
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    key(cx, "ctrl-b");
    check(cx, 18, 7, "Balatro");
    capture(cx, "imported-rail");
    key(cx, "ctrl-i");
    cx.update(|_, c| {
        let scan = view.read(c).import.as_ref().unwrap();
        assert_eq!((scan.known, scan.count()), (18, 0));
    });
    key(cx, "ctrl-enter");
    check(cx, 18, 7, "Balatro");
    key(cx, "ctrl-z");
    check(cx, 7, 1, "Hollow Knight");
    key(cx, "ctrl-shift-n");
    capture(cx, "create");
    key(cx, "escape ctrl-n");
    capture(cx, "manual");
    cx.simulate_input("Example");
    key(cx, "tab");
    cx.simulate_input("Creator");
    key(cx, "tab");
    cx.simulate_input("/bin/true");
    key(cx, "ctrl-enter");
    check(cx, 13, 6, "Example");
    key(cx, "enter");
    cx.update(|_, c| assert_eq!(view.read(c).simulated.len(), 1));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.simulate_resize(size(px(720.), px(480.)));
    check(cx, 13, 3, "Example");
    capture(cx, "narrow");
    check_footer(&out, "narrow", 64., 720., 480.);
    // End of the final 251 px tile should sit 32 px above the action bar.
    check_bounds(
        &out,
        "narrow",
        "quad",
        [147., 480. - 64. - 32. - 251., 150., 225.],
    );
    // The selected game is in the final row. Seek to the start, then grab
    // inside the thumb, leave the track horizontally and release over a tile.
    let m = Modifiers::default();
    let pos = |x, y| point(px(x), px(y));
    let (_, extent) = scroll(cx);
    assert!(extent > 100.);
    click(cx, 714., 100.);
    assert!(scroll(cx).0.abs() < 1.);
    cx.simulate_mouse_down(pos(714., 116.), MouseButton::Left, m);
    draw(cx);
    assert!(scroll(cx).0.abs() < 1.);
    cx.simulate_mouse_move(pos(450., 404.), Some(MouseButton::Left), m);
    draw(cx);
    assert!((scroll(cx).0 + extent).abs() < 1.);
    cx.simulate_mouse_up(pos(450., 404.), MouseButton::Left, m);
    draw(cx);
    cx.simulate_mouse_move(pos(680., 110.), None, m);
    draw(cx);
    assert!((scroll(cx).0 + extent).abs() < 1.);
    check(cx, 13, 3, "Example");
    assert!(cx.update(|_, a| view.read(a).simulated.is_empty()));
    click(cx, 32., 448.);
    cx.update(|_, c| assert!(view.read(c).drawer && !view.read(c).rail));
    capture(cx, "drawer");
    check_toggle(&out, "drawer", 480. - 47.5);
    click(cx, 32., 448.);
    cx.update(|_, c| assert!(!view.read(c).drawer && view.read(c).rail));
    key(cx, "ctrl-b");
    click(cx, 580., 120.);
    cx.update(|_, c| assert!(!view.read(c).drawer));
    key(cx, "ctrl-b escape");
    check(cx, 13, 3, "Example");
    click(cx, 32., 232.);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.drawer && !app.rail && !app.panel.visible());
        assert!(!app.paths.view().collapsed);
    });
    key(cx, "escape");
    cx.simulate_resize(size(px(390.), px(730.)));
    check(cx, 13, 2, "Example");
    capture(cx, "mobile");
    check_toggle(&out, "mobile", 14.);
    click(cx, 32., 30.);
    cx.update(|_, c| assert!(view.read(c).drawer));
    capture(cx, "mobile-drawer");
    check_toggle(&out, "mobile-drawer", 14.);
    click(cx, 32., 30.);
    cx.update(|_, c| assert!(!view.read(c).drawer));
    click(cx, 32., 30.);
    click(cx, 228., 698.);
    cx.update(|_, c| {
        assert!(matches!(view.read(c).panel, Panel::Settings) && !view.read(c).drawer)
    });
    capture(cx, "mobile-settings");
    key(cx, "escape ctrl-2");
    capture(cx, "mobile-list");
    let (_, list_extent) = scroll(cx);
    assert!(list_extent > 0.);
    click(cx, 383., 131.);
    assert!(scroll(cx).0.abs() < 1.);
    click(cx, 383., 661.);
    assert!((scroll(cx).0 + list_extent).abs() < 1.);
    check(cx, 13, 1, "Example");
    key(cx, "ctrl-1 ctrl-i");
    capture(cx, "mobile-import");
    check_toggle(&out, "mobile-import", 14.);
    click(cx, 32., 30.);
    cx.update(|_, c| assert!(view.read(c).drawer));
    click(cx, 32., 30.);
    cx.update(|_, c| assert!(!view.read(c).drawer && view.read(c).import.is_some()));
    key(cx, "escape");
    cx.simulate_resize(size(px(360.), px(480.)));
    capture(cx, "minimum");
    key(cx, "ctrl-b");
    click(cx, 228., 448.);
    capture(cx, "minimum-settings");
    key(cx, "tab tab tab enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    draw(cx);
    cx.update(|_, c| {
        let state = view.read(c);
        assert!(matches!(state.panel, Panel::Settings));
        assert!(state.view.list && state.paths.view().list);
        assert!(!state.paths.view().collapsed);
    });
    key(cx, "f1");
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Help)));
    key(cx, "escape ctrl-1 ctrl-e tab tab tab tab tab");
    capture(cx, "editor-focus");
    cx.update(|_, c| assert!(c.global::<ui::Controls>().editor_scroll.offset().y < px(-20.)));
    key(cx, "escape");
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    click(cx, 228., 728.);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Settings)));
    capture(cx, "settings");
    key(cx, "escape");
    cx.simulate_resize(size(px(1280.), px(760.)));
    check(cx, 13, 6, "Example");
    Ok(())
}

#[::core::prelude::v1::test]
fn controller_handoff() -> Result<()> {
    use gamepad::Button::*;
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    let root = std::env::current_dir()?
        .join("scratch/pad")
        .join(std::env::var("QA_SCALE")?);
    let paths = Paths::for_root(Some(&root))?;
    let fixture = PathBuf::from(std::env::var_os("CARTRIDGES_FIXTURE").unwrap());
    let db = Library::open_desktop(&paths.data.join("library.sqlite3"))?;
    fixture::seed(&db, &fixture)?;
    drop(db);
    let db = Library::open_desktop(&paths.data.join("library.sqlite3"))?;
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, Some(fixture), snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    cx.update(|w, _| w.activate_window());
    draw(cx);
    let tx = cx.update(|w, c| {
        assert!(w.is_window_active());
        view.read(c).sender.clone()
    });
    let pad = |cx: &mut VisualTestContext, b| {
        tx.try_send(Message::Gamepad(b)).unwrap();
        draw(cx);
    };
    let capture = |cx: &mut VisualTestContext, name: &str| {
        for _ in 0..10 {
            draw(cx);
            std::thread::sleep(Duration::from_millis(12))
        }
        cx.update(|w, _| w.qa_dump(out.join(name).to_str().unwrap()));
    };
    let using_pad = |cx: &mut VisualTestContext| cx.update(|_, c| view.read(c).using_pad());
    let selected = |cx: &mut VisualTestContext| cx.update(|_, c| view.read(c).position());
    let favorite = |cx: &mut VisualTestContext| {
        cx.update(|_, c| view.read(c).selected().unwrap().prefs.favorite)
    };
    let steam = |touchpads| {
        Message::Connection(gamepad::Status {
            connection: gamepad::Connection::SteamInput,
            touchpads,
            faces: gamepad::ABXY,
        })
    };
    tx.try_send(steam(false)).unwrap();
    draw(cx);
    assert!(
        !using_pad(cx),
        "connecting alone should not replace keyboard prompts"
    );
    cx.update(|w, c| {
        let (status, tip) = view.read(c).controller_status();
        assert_eq!(status, "Steam Input detected");
        assert!(tip.is_some_and(|s| s.contains("Steam Controller")));
        view.update(c, |app, cx| app.dispatch(Cmd::Settings, w, cx));
    });
    capture(cx, "steam-input-detected");
    cx.simulate_resize(size(px(360.), px(480.)));
    draw(cx);
    cx.update(|_, c| c.global::<ui::Controls>().dialog_scroll.scroll_to_bottom());
    capture(cx, "steam-input-small");
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    // Keep the next row offscreen to check that a downward navigation
    // step moves the viewport as well as the selection.
    cx.simulate_resize(size(px(1280.), px(480.)));
    let pointer = point(px(290.), px(100.));
    cx.simulate_mouse_move(pointer, None, Modifiers::default());
    tx.try_send(steam(true)).unwrap();
    draw(cx);
    assert!(!using_pad(cx));
    cx.update(|_, c| assert!(view.read(c).controller.touchpads));
    pad(cx, Right);
    pad(cx, Down);
    assert!(using_pad(cx));
    cx.update(|_, c| {
        assert_eq!(
            view.read(c).controller_status(),
            ("Steam Input active", None)
        )
    });
    assert_eq!(selected(cx), 7);
    cx.update(|_, c| {
        let scroll = view.read(c).scroll.0.borrow();
        assert!(scroll.base_handle.offset().y < px(-200.));
    });
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    cx.simulate_mouse_move(pointer, None, Modifiers::default());
    assert!(
        using_pad(cx),
        "stationary pointer cancelled controller mode"
    );
    capture(cx, "controller");
    check_footer(&out, "controller", 256., 1280., 760.);
    cx.simulate_keystrokes("left");
    draw(cx);
    assert!(!using_pad(cx));
    cx.update(|_, c| assert!(view.read(c).controller_status().1.is_some()));
    assert_eq!(selected(cx), 6);
    cx.simulate_keystrokes("right");
    draw(cx);
    assert_eq!(selected(cx), 7);
    capture(cx, "keyboard");
    // Changing input devices should replace the actions without moving or
    // reformatting the title and the last-played line for the same game.
    let summary = |name: &str| {
        let scale: f32 = std::env::var("QA_SCALE").unwrap().parse().unwrap();
        let [x, y, w, h] = [272., 700., 260., 54.].map(|v| (v * scale).round() as u32);
        image::open(out.join(format!("{name}.png")))
            .unwrap()
            .crop_imm(x, y, w, h)
            .to_rgb8()
    };
    let keyboard = summary("keyboard");
    let controller = summary("controller");
    assert!(keyboard == controller, "Selection moved on input change");
    for line in [0, 1] {
        let half = keyboard.height() / 2;
        assert!(
            keyboard
                .rows()
                .skip(line * half as usize)
                .take(half as usize)
                .flatten()
                .any(|pixel| pixel[0] > 120),
            "Missing selection text in row {line}"
        );
    }
    cx.simulate_keystrokes("left");
    draw(cx);
    // Left from row two, column one must not wrap into the previous row.
    assert_eq!(selected(cx), 6);
    let target = cx.update(|_, c| view.read(c).view.selected.clone());
    pad(cx, Left);
    pad(cx, Down);
    cx.update(|_, c| {
        let state = view.read(c);
        assert!(matches!(
            state.input_mode,
            controller::InputMode::Sidebar(_, controller::SidebarItem::Scope(Scope::Favorites))
        ));
        assert_eq!(state.view.scope, Scope::All);
        assert_eq!(state.view.selected, target);
    });
    capture(cx, "controller-sidebar");
    for collapsed in [true, false] {
        pad(cx, West);
        cx.update(|_, c| {
            let app = view.read(c);
            assert_eq!(app.rail, collapsed);
            assert_eq!(app.paths.view().collapsed, collapsed);
            assert_eq!(app.view.selected, target);
            assert!(matches!(
                app.input_mode,
                controller::InputMode::Sidebar(_, controller::SidebarItem::Scope(Scope::Favorites))
            ));
        });
    }
    // At compact widths X toggles the overlay and rail, preserving the
    // saved desktop preference and the current sidebar target.
    cx.simulate_resize(size(px(720.), px(480.)));
    draw(cx);
    for open in [true, false] {
        pad(cx, West);
        cx.update(|_, c| {
            let app = view.read(c);
            assert_eq!(app.drawer, open);
            assert!(!app.paths.view().collapsed);
            assert!(matches!(
                app.input_mode,
                controller::InputMode::Sidebar(_, controller::SidebarItem::Scope(Scope::Favorites))
            ));
        });
    }
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    pad(cx, Right);
    cx.update(|_, c| assert_eq!(view.read(c).view.selected, target));
    cx.simulate_resize(size(px(1845.), px(760.)));
    draw(cx);
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    pad(cx, East);
    pad(cx, East);
    capture(cx, "controller-rail");
    cx.update(|_, c| {
        assert_eq!(view.read(c).grid.columns, 10);
        assert_eq!(view.read(c).view.selected, target);
    });
    pad(cx, Down);
    assert_eq!(selected(cx), 11, "Clamp to the last tile in a short row");
    pad(cx, Up);
    assert_eq!(selected(cx), 1);
    pad(cx, East);
    pad(cx, Down);
    pad(cx, Down);
    pad(cx, Down);
    pad(cx, South);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(!app.rail && !app.panel.visible());
        assert!(matches!(&app.input_mode,
            controller::InputMode::Sidebar(_, controller::SidebarItem::Scope(Scope::Playlist(id)))
            if *id == app.snap.playlists[0].id));
    });
    pad(cx, East);
    assert_eq!(selected(cx), 1);
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    // The plus on the collapsed rail opens source management. A on a
    // setting must not launch the tile underneath the dialog.
    pad(cx, East);
    for _ in 0..8 {
        pad(cx, Down);
    }
    pad(cx, South);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::ManageSources)));
    pad(cx, Down);
    pad(cx, South);
    cx.update(|_, c| assert!(view.read(c).simulated.is_empty()));
    pad(cx, East);
    assert_eq!(selected(cx), 1);
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    pad(cx, Up);
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    let before = favorite(cx);
    // A bar opened by the handle stays open when controller focus returns
    // to the Gallery. Capture it for comparison with a temporary opening.
    let handle = |cx: &mut VisualTestContext, y| {
        cx.simulate_click(point(px(768.), px(y)), Modifiers::default());
        advance_bar(cx, 200);
        cx.simulate_mouse_move(point(px(500.), px(76.)), None, Modifiers::default());
        cx.simulate_keystrokes("escape");
        draw(cx);
    };
    handle(cx, 701.);
    capture(cx, "handle-details");
    pad(cx, West);
    pad(cx, East);
    cx.update(|_, c| assert_eq!(view.read(c).details_height(), Some(208.)));
    // The Gallery stays interactive. Clicking the next game releases
    // controller focus, so the arrow key navigates instead of scrolling.
    pad(cx, West);
    cx.simulate_click(point(px(462.), px(144.)), Modifiers::default());
    draw(cx);
    assert_eq!(selected(cx), 1);
    cx.update(|_, c| assert!(!view.read(c).panel.visible()));
    cx.simulate_keystrokes("left");
    draw(cx);
    assert_eq!(selected(cx), 0);
    handle(cx, 493.);
    pad(cx, West);
    advance_bar(cx, 100);
    cx.update(|w, c| {
        let app = view.read(c);
        assert!(matches!(app.panel, Panel::GalleryDetails));
        assert!(app.panel_focus.is_focused(w));
        assert!(app.paths.sizes().details_collapsed);
        assert_eq!(app.gallery_height, 656.);
    });
    advance_bar(cx, 100);
    capture(cx, "controller-details");
    check_bounds(
        &out,
        "controller-details",
        "quad",
        [256., 488., 1024., 272.],
    );
    check_bounds(&out, "controller-details", "quad", [1146., 712., 112., 34.]);
    let details = |name: &str| -> Result<_> {
        let scale: f32 = std::env::var("QA_SCALE")?.parse()?;
        let [x, y, w, h] = [256., 488., 1024., 208.].map(|v| (v * scale).round() as u32);
        Ok(image::open(out.join(format!("{name}.png")))?
            .crop_imm(x, y, w, h)
            .to_rgb8())
    };
    assert!(
        details("handle-details")? == details("controller-details")?,
        "Controller focus changed the Gallery details pane"
    );
    let grid_details = cx.update(|_, c| c.global::<ui::Controls>().detail_scroll.bounds());
    // Only the new ring contracts. The poster stays fixed for every frame.
    pad(cx, Right);
    for (name, ms, outset) in [
        ("ring-start", 0, 8.),
        ("ring-middle", 80, 5.),
        ("ring-settled", 80, 4.),
    ] {
        advance_bar(cx, ms);
        cx.update(|w, _| w.qa_dump(out.join(name).to_str().unwrap()));
        check_bounds(&out, name, "quad", [444., 126., 150., 225.]);
        check_bounds(
            &out,
            name,
            "quad",
            [
                444. - outset,
                126. - outset,
                150. + 2. * outset,
                6. + outset,
            ],
        );
    }
    // D-pad and left stick browse the Gallery, including an offscreen
    // row, without changing the bindings or focus of the expanded bar.
    pad(cx, Down);
    advance_bar(cx, 160);
    assert_eq!(selected(cx), 7);
    cx.update(|w, c| {
        let app = view.read(c);
        assert!(matches!(app.panel, Panel::GalleryDetails));
        assert!(app.panel_focus.is_focused(w));
        assert!(app.scroll.0.borrow().base_handle.offset().y < px(0.));
        assert_eq!(c.global::<ui::Controls>().detail_scroll.offset().y, px(0.));
    });
    capture(cx, "controller-browse-details");
    pad(cx, Left);
    pad(cx, Up);
    assert_eq!(selected(cx), 0);
    assert_eq!(favorite(cx), before);
    pad(cx, South);
    cx.update(|_, c| assert!(view.read(c).simulated.is_empty()));
    pad(cx, West);
    assert_ne!(favorite(cx), before);
    pad(cx, West);
    pad(cx, West);
    assert_eq!(favorite(cx), before);
    pad(cx, North);
    pad(cx, Down);
    pad(cx, South);
    cx.update(|_, c| {
        let state = view.read(c);
        assert!(matches!(&state.panel, Panel::Memberships(id) if Some(id) == state.view.selected.as_ref()));
        assert!(state.simulated.is_empty());
    });
    pad(cx, East);
    assert_eq!(selected(cx), 0);
    pad(cx, East);
    pad(cx, Down);
    pad(cx, South);
    cx.update(|_, c| assert_eq!(view.read(c).view.scope, Scope::Favorites));
    pad(cx, RightShoulder);
    cx.update(|_, c| assert!(view.read(c).playlist().is_some()));
    pad(cx, West);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Details)));
    let playlist_game = selected(cx);
    pad(cx, Down);
    assert_eq!(selected(cx), playlist_game);
    pad(cx, East);
    pad(cx, East);
    for _ in 0..4 {
        pad(cx, Up);
    }
    pad(cx, South);
    cx.update(|_, c| assert_eq!(view.read(c).view.scope, Scope::All));
    pad(cx, West);
    pad(cx, North);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::More)));
    pad(cx, Down);
    pad(cx, South);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::GalleryDetails)));
    pad(cx, East);
    pad(cx, Start);
    capture(cx, "controller-settings");
    pad(cx, Down);
    pad(cx, Right);
    pad(cx, South);
    cx.update(|_, c| {
        let state = view.read(c);
        assert!(matches!(state.panel, Panel::Settings) && state.view.list);
        assert!(state.simulated.is_empty());
    });
    pad(cx, Back);
    capture(cx, "controller-help");
    cx.simulate_resize(size(px(360.), px(480.)));
    capture(cx, "controller-help-small");
    let help_y = |cx: &mut VisualTestContext| {
        cx.update(|_, c| c.global::<ui::Controls>().dialog_scroll.offset().y)
    };
    pad(cx, Scroll(4.5));
    assert_eq!(help_y(cx), px(-4.5));
    pad(cx, Scroll(-8.));
    assert_eq!(help_y(cx), px(0.));
    // View, Menu, and the contextual Menu shortcut must all fit in the first column.
    let scale: f32 = std::env::var("QA_SCALE")?.parse()?;
    let log = std::fs::read_to_string(out.join("controller-help-small.txt"))?;
    let icons = log
        .lines()
        .filter(|line| line.starts_with("image "))
        .filter(|line| {
            let (_, clip) = line.split_once(" clip ").unwrap();
            let [x, _, width, height]: [f32; 4] = clip
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            (x - 39. * scale).abs() <= 1.01
                && (width - 16. * scale).abs() <= 1.01
                && (height - 16. * scale).abs() <= 1.01
        })
        .count();
    assert_eq!(icons, 3, "Incomplete controller shortcuts at {scale}×");
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Help)));
    cx.simulate_mouse_move(point(px(700.), px(300.)), None, Modifiers::default());
    draw(cx);
    assert!(!using_pad(cx));
    pad(cx, East);
    cx.simulate_resize(size(px(360.), px(480.)));
    draw(cx);
    pad(cx, East);
    capture(cx, "controller-drawer");
    cx.update(|_, c| assert!(view.read(c).drawer));
    pad(cx, Scroll(90.5));
    draw(cx);
    cx.update(|_, c| {
        let app = view.read(c);
        assert_eq!(c.global::<ui::Controls>().nav_scroll.offset().y, px(-90.5));
        assert_eq!(app.scroll.0.borrow().base_handle.offset().y, px(0.));
        assert!(matches!(app.input_mode, controller::InputMode::Sidebar(..)));
    });
    pad(cx, Down);
    cx.update(|_, c| assert!(c.global::<ui::Controls>().nav_scroll.offset().y > px(-90.5)));
    pad(cx, West);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(!app.drawer);
        assert!(matches!(app.input_mode, controller::InputMode::Gamepad(_)));
    });
    pad(cx, West);
    advance_bar(cx, 200);
    capture(cx, "controller-list-details");
    check_bounds(
        &out,
        "controller-list-details",
        "quad",
        [0., 256., 360., 224.],
    );
    check_bounds(
        &out,
        "controller-list-details",
        "quad",
        [16., 277., 80., 120.],
    );
    check_bounds(
        &out,
        "controller-list-details",
        "quad",
        [158., 259., 44., 4.],
    );
    let gallery_y = |cx: &mut VisualTestContext| {
        cx.update(|_, c| view.read(c).scroll.0.borrow().base_handle.offset().y)
    };
    let top = gallery_y(cx);
    pad(cx, Scroll(3.25));
    pad(cx, Scroll(2.5));
    assert_eq!(gallery_y(cx), top);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.view.list && matches!(app.panel, Panel::GalleryDetails));
        assert_eq!(app.position(), 0);
        assert_eq!(
            c.global::<ui::Controls>().detail_scroll.offset().y,
            px(-5.75)
        );
        assert!(app.simulated.is_empty());
    });
    // A new game starts at the top of its own details, even after scrolling
    // the previous game's description with the right stick.
    pad(cx, Down);
    assert_eq!(selected(cx), 1);
    cx.update(|_, c| {
        assert_eq!(c.global::<ui::Controls>().detail_scroll.offset().y, px(0.));
    });
    pad(cx, East);
    advance_bar(cx, 200);
    pad(cx, Scroll(4.25));
    pad(cx, Scroll(3.5));
    assert_eq!(gallery_y(cx), px(-7.75));
    assert_eq!(selected(cx), 1);
    pad(cx, Scroll(-20.));
    assert_eq!(gallery_y(cx), px(0.));
    pad(cx, West);
    advance_bar(cx, 200);
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    cx.update(|_, c| {
        let scroll = &c.global::<ui::Controls>().detail_scroll;
        assert_eq!(scroll.bounds(), grid_details);
        assert_eq!(view.read(c).position(), 1);
    });
    pad(cx, East);
    advance_bar(cx, 100);
    cx.update(|_, c| assert_eq!(view.read(c).gallery_height, 656.));
    advance_bar(cx, 100);
    cx.update(|_, c| assert_eq!(view.read(c).gallery_height, 760.));
    assert_eq!(selected(cx), 1);
    pad(cx, Disconnected);
    assert!(!using_pad(cx));
    cx.simulate_keystrokes("ctrl-p");
    draw(cx);
    pad(cx, Down);
    pad(cx, South);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Memberships(_))));
    pad(cx, East);
    cx.simulate_keystrokes("ctrl-k");
    draw(cx);
    pad(cx, South);
    cx.update(|_, c| assert!(view.read(c).simulated.is_empty()));
    cx.deactivate_window();
    draw(cx);
    pad(cx, South);
    pad(cx, Right);
    assert_eq!(selected(cx), 1);
    cx.update(|_, c| assert!(view.read(c).simulated.is_empty()));
    cx.update(|w, _| w.activate_window());
    draw(cx);
    pad(cx, South);
    pad(cx, South);
    cx.update(|_, c| {
        let state = view.read(c);
        assert_eq!(state.simulated, [state.ids[1].clone()]);
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.simulate_resize(size(px(360.), px(480.)));
    draw(cx);
    cx.executor().advance_clock(Duration::from_secs(5));
    pad(cx, Down);
    capture(cx, "controller-small");
    let narrow_selection = selected(cx);
    pad(cx, East);
    cx.update(|_, c| assert!(view.read(c).drawer));
    pad(cx, Disconnected);
    cx.update(|_, c| assert!(!view.read(c).drawer));
    assert_eq!(selected(cx), narrow_selection);
    // X also closes a drawer opened before switching to the controller.
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    cx.update(|_, c| assert!(view.read(c).drawer));
    pad(cx, West);
    cx.update(|_, c| assert!(!view.read(c).drawer));
    assert_eq!(selected(cx), narrow_selection);
    pad(cx, East);
    pad(cx, Right);
    assert_eq!(selected(cx), narrow_selection);
    cx.simulate_event(ScrollWheelEvent {
        position: point(px(150.), px(230.)),
        delta: ScrollDelta::Lines(point(0., -1.)),
        ..Default::default()
    });
    draw(cx);
    assert!(!using_pad(cx));
    capture(cx, "keyboard-small");
    cx.simulate_keystrokes("ctrl-i");
    draw(cx);
    pad(cx, Down);
    capture(cx, "controller-import");
    pad(cx, North);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Sources)));
    pad(cx, East);
    pad(cx, East);
    cx.update(|_, c| assert!(view.read(c).import.is_none()));
    Ok(())
}

#[::core::prelude::v1::test]
fn empty_navigation() -> Result<()> {
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    let root = std::env::current_dir()?
        .join("scratch/blank")
        .join(std::env::var("QA_SCALE")?);
    let paths = Paths::for_root(Some(&root))?;
    let fixture = PathBuf::from(std::env::var_os("CARTRIDGES_FIXTURE").unwrap());
    let db = Library::open_desktop(&paths.data.join("library.sqlite3"))?;
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) =
        test.add_window_view(move |w, cx| Launcher::open(db, paths, Some(fixture), snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    cx.update(|w, c| {
        assert_eq!(view.read(c).visible_sources().count(), 0);
        w.qa_dump(out.join("empty").to_str().unwrap())
    });
    check_footer(&out, "empty", 256., 1280., 760.);
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    cx.simulate_click(point(px(32.), px(232.)), Modifiers::default());
    draw(cx);
    cx.update(|_, c| assert!(!view.read(c).rail && !view.read(c).panel.visible()));
    cx.simulate_click(point(px(80.), px(317.)), Modifiers::default());
    draw(cx);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::Picker(None))));
    cx.simulate_keystrokes("escape");
    draw(cx);
    cx.simulate_click(point(px(80.), px(435.)), Modifiers::default());
    draw(cx);
    cx.update(|_, c| assert!(matches!(view.read(c).panel, Panel::ManageSources)));
    Ok(())
}

#[::core::prelude::v1::test]
fn retroarch_navigation() -> Result<()> {
    use gamepad::Button::*;
    let root = tempfile::tempdir()?;
    let paths = Paths::for_root(Some(root.path()))?;
    let db = Library::open_desktop(&paths.data.join("library.sqlite3"))?;
    let mut scan = Scan {
        profile: Profile {
            id: uid(),
            source: Source::RetroArch,
            enabled: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut keys = Vec::new();
    for name in ["Game Boy", "Wii"] {
        keys.push((scan.profile.id.clone(), name.into()));
        scan.entries.push(Candidate {
            profile: scan.profile.id.clone(),
            key: name.into(),
            source: Source::RetroArch,
            available: true,
            data: Metadata {
                title: format!("Test game for {name}"),
                platform: Some(name.into()),
                ..Default::default()
            },
        });
    }
    db.commit(&[scan], &keys, &View::default())?;
    let snap = db.snapshot()?;
    let mut test = TestAppContext::single();
    test.qa_assets(Assets);
    test.update(input::bindings);
    let (view, cx) = test
        .add_window_view(move |w, cx| Launcher::open(db, paths, Some(PathBuf::new()), snap, w, cx));
    cx.simulate_resize(size(px(1280.), px(760.)));
    cx.update(|w, _| w.activate_window());
    draw(cx);
    let selected = cx.update(|_, c| view.read(c).view.selected.clone());
    let open = |cx: &mut VisualTestContext, saved_collapsed| {
        cx.simulate_click(point(px(32.), px(299.)), Modifiers::default());
        draw(cx);
        cx.update(|_, c| {
            let app = view.read(c);
            assert!(app.rail && !app.drawer && matches!(app.panel, Panel::Systems));
            assert_eq!(app.paths.view().collapsed, saved_collapsed);
            assert_eq!(app.view.scope, Scope::All);
            assert_eq!(app.view.selected, selected);
        });
    };
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    open(cx, true);
    cx.simulate_keystrokes("escape");
    draw(cx);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.rail && !app.panel.visible());
        assert_eq!(app.view.selected, selected);
    });
    // A compact window uses the same picker without changing the desktop preference.
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    cx.simulate_resize(size(px(720.), px(480.)));
    draw(cx);
    open(cx, false);
    let out = PathBuf::from(std::env::var_os("QA_OUT").unwrap());
    cx.update(|w, _| w.qa_dump(out.join("retroarch-systems").to_str().unwrap()));
    cx.simulate_click(point(px(360.), px(310.)), Modifiers::default());
    draw(cx);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(app.rail && !app.drawer && !app.panel.visible());
        assert_eq!(app.view.scope, Scope::Platform("Wii".into()));
    });
    let tx = cx.update(|_, c| view.read(c).sender.clone());
    for button in [East, South, Down, Down, South] {
        tx.try_send(Message::Gamepad(button)).unwrap();
        draw(cx);
    }
    cx.update(|_, c| {
        let app = view.read(c);
        assert_eq!(app.view.scope, Scope::Platform("Game Boy".into()));
        assert!(app.rail && !app.drawer && !app.panel.visible() && app.simulated.is_empty());
    });
    // The source row in the open drawer also opens the picker, even with a system selected.
    cx.simulate_resize(size(px(720.), px(760.)));
    draw(cx);
    cx.simulate_keystrokes("ctrl-b");
    draw(cx);
    cx.simulate_click(point(px(80.), px(427.)), Modifiers::default());
    draw(cx);
    cx.update(|_, c| {
        let app = view.read(c);
        assert!(!app.drawer && matches!(app.panel, Panel::Systems));
    });
    cx.simulate_click(point(px(360.), px(370.)), Modifiers::default());
    draw(cx);
    cx.simulate_resize(size(px(1280.), px(760.)));
    draw(cx);
    cx.update(|_, c| {
        let app = view.read(c);
        assert_eq!(app.view.scope, Scope::Source(Source::RetroArch));
        assert!(app.systems_visible() && !app.panel.visible());
    });
    Ok(())
}
