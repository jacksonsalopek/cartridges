use super::*;

#[test]
fn face_prompts_follow_physical_labels_without_remapping_input() {
    assert_eq!(face_labels([0; 4]), ABXY);
    assert_eq!(face_labels([1, 2, 3, 4]), ABXY);
    assert_eq!(face_labels([2, 1, 4, 3]), ["B", "A", "Y", "X"]);
    assert_eq!(
        face_labels([5, 6, 7, 8]),
        ["Cross", "Circle", "Square", "Triangle"]
    );
}

#[test]
fn distinguishes_steam_input_from_the_physical_receiver() {
    assert_eq!(Connection::identify(0x28de, 0x11ff), Connection::SteamInput);
    assert_eq!(Connection::identify(0x28de, 0x1304), Connection::Valve);
    assert_eq!(Connection::identify(0x045e, 0x028e), Connection::Other);
}

#[test]
fn controls_held_at_start_and_chords_cannot_confirm() {
    let start = Instant::now();
    let mut nav = Navigation::default();
    let mut keys = |ms, bits| {
        nav.update(
            Sample {
                bits,
                ..Default::default()
            },
            start + Duration::from_millis(ms),
        )
    };
    assert_eq!(keys(0, 0), None);
    assert_eq!(keys(8, 1), None);
    assert_eq!(keys(900, 1), None);
    assert_eq!(keys(910, 0), None);
    assert_eq!(keys(975, 0), None);
    assert_eq!(keys(990, 3), None);
    assert_eq!(keys(1010, 1), None);
    assert_eq!(keys(1030, 0), None);
    for (i, (index, button)) in ACTIONS.into_iter().enumerate() {
        let ms = 1100 + i as u64 * 1000;
        assert_eq!(keys(ms, 1 << index), Some(button));
        assert_eq!(keys(ms + 900, 1 << index), None);
        assert_eq!(keys(ms + 950, 0), None);
    }
}

#[test]
fn stick_has_hysteresis_and_dpad_shares_one_repeat_clock() {
    let start = Instant::now();
    let mut nav = Navigation::default();
    let mut read = |ms, x, y, bits| {
        nav.update(
            Sample {
                sticks: [[x, y], [0, 0]],
                bits,
                ..Default::default()
            },
            start + Duration::from_millis(ms),
        )
    };
    assert_eq!(read(0, 0, 0, 0), None);
    assert_eq!(read(60, 0, 0, 0), None);
    assert_eq!(read(70, 9000, -200, 0), None);
    assert_eq!(read(80, i16::MIN, 0, 0), Some(Button::Left));
    assert_eq!(read(100, -12000, 0, 0), None);
    assert_eq!(read(200, -20000, -21300, 0), None);
    assert_eq!(read(300, -25000, 0, 1 << 13), None);
    assert_eq!(read(441, 0, 0, 1 << 13), Some(Button::Left));
    assert_eq!(read(445, 0, 0, 1 << 13), None);
    assert_eq!(read(542, 0, 0, 1 << 13), Some(Button::Left));
    assert_eq!(read(550, 0, 0, 0), None);
    assert_eq!(read(560, 0, i16::MAX, 0), Some(Button::Down));
    assert_eq!(read(920, 0, i16::MAX, 0), Some(Button::Down));
    assert_eq!(read(930, 0, i16::MAX, 1 << 11), Some(Button::Up));
    assert_eq!(read(940, 0, 0, 1 << 14), Some(Button::Right));
}

#[test]
fn right_stick_scrolls_proportionally_without_steps_or_repeat_delay() {
    let start = Instant::now();
    let mut nav = Navigation::default();
    let mut read = |ms, y| {
        nav.update(
            Sample {
                sticks: [[0, 0], [0, y]],
                ..Default::default()
            },
            start + Duration::from_millis(ms),
        )
    };
    assert_eq!(read(0, i16::MAX), None);
    assert_eq!(read(100, i16::MAX), None);
    assert_eq!(read(110, 0), None);
    assert_eq!(read(170, 0), None);
    assert_eq!(read(180, 9_999), None);
    let Some(Button::Scroll(fine)) = read(190, 16_000) else {
        panic!()
    };
    let Some(Button::Scroll(fast)) = read(200, i16::MAX) else {
        panic!()
    };
    assert!(fine > 0. && fine < 1. && fast > fine && fast < 10.);
    assert_eq!(read(220, i16::MAX), Some(Button::Scroll(fast * 2.)));
    assert!(matches!(read(230, i16::MIN), Some(Button::Scroll(d)) if d < 0.));
    assert_eq!(read(240, 0), None);
}

#[test]
fn triggers_require_release_and_do_not_repeat_or_confirm_chords() {
    let start = Instant::now();
    let mut nav = Navigation::default();
    let mut read = |ms, left, right, bits| {
        nav.update(
            Sample {
                bits,
                triggers: [left, right],
                ..Default::default()
            },
            start + Duration::from_millis(ms),
        )
    };
    let held = i16::MAX;
    assert_eq!(read(0, 0, held, 0), None);
    assert_eq!(read(75, 0, held, 0), None);
    assert_eq!(read(85, 0, 0, 0), None);
    assert_eq!(read(145, 0, 0, 0), None);
    assert_eq!(read(155, TRIGGER_PRESS - 1, 0, 0), None);
    assert_eq!(read(165, TRIGGER_PRESS, 0, 0), Some(Button::LeftTrigger));
    assert_eq!(read(175, TRIGGER_RELEASE + 1, 0, 0), None);
    assert_eq!(read(900, held, 0, 0), None);
    assert_eq!(read(910, TRIGGER_RELEASE, 0, 0), None);
    assert_eq!(read(920, held, held, 0), None);
    assert_eq!(read(930, 0, held, 0), None);
    assert_eq!(read(940, 0, 0, 0), None);
    assert_eq!(read(950, 0, held, 1), None);
    assert_eq!(read(960, 0, 0, 1), None);
    assert_eq!(read(970, 0, 0, 0), None);
    assert_eq!(read(980, 0, held, 0), Some(Button::RightTrigger));
}

#[test]
fn a_touch_owns_its_gesture_and_never_confirms() {
    let start = Instant::now();
    let mut nav = Navigation::default();
    let finger = |pad, x, y| {
        Touch::One(Finger {
            pad,
            index: 0,
            x,
            y,
        })
    };
    let mut read = |ms, touch, axis, bits| {
        nav.update(
            Sample {
                bits,
                sticks: [[0, 0], [axis, 0]],
                touch,
                ..Default::default()
            },
            start + Duration::from_millis(ms),
        )
    };
    // No navigation from an already held touch or stick.
    assert_eq!(read(0, finger(1, 0., 0.), 0, 0), None);
    assert_eq!(read(75, finger(1, 0.8, 0.), 0, 0), None);
    assert_eq!(read(165, Touch::None, i16::MAX, 0), None);
    assert_eq!(read(185, Touch::None, 0, 0), None);
    assert_eq!(read(245, Touch::None, 0, 0), None);
    // Tap and short movement are ignored. Resting never auto-repeats.
    assert_eq!(read(250, finger(0, 0., 0.), 0, 0), None);
    assert_eq!(read(260, finger(0, 0.18, 0.01), 0, 0), None);
    assert_eq!(read(270, Touch::None, 0, 1), None);
    assert_eq!(read(275, Touch::None, 0, 0), None);
    assert_eq!(read(280, finger(1, 0.9, 0.4), i16::MAX, 0), None);
    assert_eq!(
        read(290, finger(1, 0.58, 0.32), i16::MAX, 0),
        Some(Button::Left)
    );
    assert_eq!(read(305, finger(1, 0.3, 0.39), i16::MAX, 0), None);
    assert_eq!(
        read(400, finger(1, 0.2, 0.41), i16::MAX, 0),
        Some(Button::Left)
    );
    assert_eq!(read(925, finger(1, 0.2, 0.41), i16::MAX, 0), None);
    assert_eq!(read(935, Touch::None, i16::MAX, 0), None);
    // A second tap must never inherit the first drag's anchor, even when
    // a mirrored axis becomes neutral only as that new tap arrives.
    assert_eq!(read(940, finger(1, 0.9, 0.4), 0, 0), None);
    assert_eq!(read(945, Touch::None, 0, 0), None);
    // Multiple contacts and action chords are drained, never deferred.
    assert_eq!(read(955, finger(0, 0.5, 0.9), 0, 0), None);
    assert_eq!(read(965, Touch::Ambiguous, 0, 0), None);
    assert_eq!(read(975, finger(0, 0.5, 0.), 0, 0), None);
    assert_eq!(read(985, Touch::None, 0, 0), None);
    assert_eq!(read(995, finger(1, 0.9, 0.9), 0, 0), None);
    assert_eq!(read(1005, finger(1, 0.8, 0.4), 0, 1), None);
    assert_eq!(read(1015, Touch::None, 0, 1), None);
    assert_eq!(read(1025, Touch::None, 0, 0), None);
    // Horizontal right-stick input never moves the selection.
    assert_eq!(read(1035, Touch::None, i16::MAX, 0), None);
    assert_eq!(
        read(1395, Touch::None, i16::MAX, 1 << 14),
        Some(Button::Right)
    );
    assert_eq!(read(1400, Touch::None, i16::MAX, 0), None);
}

// SDL_VirtualJoystickDesc and SDL_VirtualJoystickTouchpadDesc from
// SDL3/SDL_joystick.h. Sensor, userdata and callback pointers are NULL.
#[repr(C)]
struct VirtualTouchpad {
    fingers: u16,
    padding: [u16; 3],
}

#[repr(C)]
struct VirtualPad {
    version: u32,
    kind: u16,
    padding: u16,
    vendor: u16,
    product: u16,
    axes: u16,
    buttons: u16,
    balls: u16,
    hats: u16,
    touchpads: u16,
    unused: [u16; 3],
    button_mask: u32,
    axis_mask: u32,
    name: *const c_char,
    touchpad_desc: *const VirtualTouchpad,
    unused_pointers: [*const c_void; 10],
}

#[test]
fn sdl_virtual_pad_hotplug_focus_loss_and_reconnect() {
    // Skip on hosts without the optional SDL3 runtime. Keep this probe
    // independent of real hardware and don't open a user's controllers.
    let Some(sdl) = Sdl::load() else { return };
    // SAFETY: the function signatures and descriptor follow SDL 3.2+.
    // All virtual joysticks are explicitly closed before teardown.
    unsafe {
        (sdl.hint)(c"SDL_JOYSTICK_HIDAPI".as_ptr(), c"0".as_ptr());
        assert!(sdl.initialize());
        if !sdl.ids().unwrap().is_empty() {
            (sdl.quit)(GAMEPAD);
            return;
        }
        let lib = &sdl._lib;
        let attach = lib
            .get::<unsafe extern "C" fn(*const VirtualPad) -> u32>(b"SDL_AttachVirtualJoystick")
            .unwrap();
        let detach = lib
            .get::<unsafe extern "C" fn(u32) -> bool>(b"SDL_DetachVirtualJoystick")
            .unwrap();
        let open = lib
            .get::<unsafe extern "C" fn(u32) -> Pad>(b"SDL_OpenJoystick")
            .unwrap();
        let close = lib
            .get::<unsafe extern "C" fn(Pad)>(b"SDL_CloseJoystick")
            .unwrap();
        let set_button = lib
            .get::<unsafe extern "C" fn(Pad, i32, bool) -> bool>(b"SDL_SetJoystickVirtualButton")
            .unwrap();
        let set_axis = lib
            .get::<unsafe extern "C" fn(Pad, i32, i16) -> bool>(b"SDL_SetJoystickVirtualAxis")
            .unwrap();
        let set_touch = lib
            .get::<unsafe extern "C" fn(Pad, i32, i32, bool, f32, f32, f32) -> bool>(
                b"SDL_SetJoystickVirtualTouchpad",
            )
            .unwrap();
        let touchpads = [
            VirtualTouchpad {
                fingers: 2,
                padding: [0; 3],
            },
            VirtualTouchpad {
                fingers: 1,
                padding: [0; 3],
            },
        ];
        let mut desc = VirtualPad {
            version: size_of::<VirtualPad>() as u32,
            kind: 1,
            padding: 0,
            vendor: 0,
            product: 0,
            axes: 6,
            buttons: 15,
            balls: 0,
            hats: 0,
            touchpads: 0,
            unused: [0; 3],
            button_mask: 0x7fff,
            axis_mask: 0x3f,
            name: c"Cartridges test".as_ptr(),
            touchpad_desc: touchpads.as_ptr(),
            unused_pointers: [std::ptr::null(); 10],
        };
        let start = Instant::now();
        let mut poller = Poller::default();
        let mut ms = 0;
        let mut tick = |active, delay| {
            ms += delay;
            poller.tick(&sdl, active, start + Duration::from_millis(ms))
        };
        assert_eq!(tick(true, 0), None);
        // Native finger coordinates, then a six-axis Steam Input style
        // virtual controller with no finger reporting.
        for count in [2, 0] {
            desc.touchpads = count;
            let id = attach(&desc);
            assert_ne!(id, 0);
            let js = open(id);
            assert!(!js.is_null());
            // Virtual joystick axes are signed, mapped triggers are not.
            assert!(set_axis(js, 4, i16::MIN));
            assert!(set_axis(js, 5, i16::MIN));
            assert!(set_button(js, 0, true));
            assert_eq!(tick(true, 300), None);
            assert_eq!(tick(true, 80), None);
            assert!(set_button(js, 0, false));
            assert_eq!(tick(true, 10), None);
            assert_eq!(tick(true, 60), None);
            assert!(set_button(js, 0, true));
            assert_eq!(tick(true, 10), Some(Button::South));
            assert_eq!(tick(false, 10), None);
            assert_eq!(tick(true, 100), None);
            assert_eq!(tick(true, 60), None);
            assert!(set_button(js, 0, false));
            assert_eq!(tick(true, 10), None);
            assert_eq!(tick(true, 60), None);
            assert!(set_axis(js, 0, i16::MAX));
            assert_eq!(tick(true, 10), Some(Button::Right));
            assert!(set_axis(js, 0, 0));
            assert_eq!(tick(true, 10), None);
            assert!(set_axis(js, 3, i16::MIN));
            assert!(matches!(tick(true, 10), Some(Button::Scroll(d)) if d < 0.));
            assert!(set_axis(js, 3, 0));
            assert!(set_axis(js, 4, i16::MAX));
            assert_eq!(tick(true, 10), Some(Button::LeftTrigger));
            assert_eq!(tick(false, 10), None);
            assert_eq!(tick(true, 100), None);
            assert_eq!(tick(true, 100), None);
            assert!(set_axis(js, 4, i16::MIN));
            assert_eq!(tick(true, 10), None);
            assert_eq!(tick(true, 60), None);
            assert!(set_axis(js, 5, i16::MAX));
            assert_eq!(tick(true, 10), Some(Button::RightTrigger));
            assert_eq!(tick(true, 700), None);
            assert!(set_axis(js, 5, i16::MIN));
            assert_eq!(tick(true, 10), None);
            if count == 2 {
                assert!(set_touch(js, 0, 0, true, 0.12, 0.3, 1.));
                assert_eq!(tick(true, 10), None);
                assert!(set_touch(js, 0, 0, true, 0.6, 0.31, 1.));
                assert_eq!(tick(true, 10), Some(Button::Right));
                assert_eq!(tick(false, 10), None);
                assert_eq!(tick(true, 100), None);
                assert!(set_touch(js, 0, 0, true, 0.16, 0.3, 1.));
                assert_eq!(tick(true, 100), None);
                assert!(set_touch(js, 0, 0, false, 0., 0., 0.));
                assert_eq!(tick(true, 10), None);
                assert_eq!(tick(true, 60), None);
                assert!(set_touch(js, 1, 0, true, 0.5, 0.2, 1.));
                assert_eq!(tick(true, 10), None);
                assert!(set_touch(js, 1, 0, true, 0.51, 0.6, 1.));
                assert_eq!(tick(true, 10), Some(Button::Down));
            }
            close(js);
            assert!(detach(id));
            assert_eq!(tick(true, 10), Some(Button::Disconnected));
            assert_eq!(tick(true, 10), None);
        }

        // The Steam Controller Puck supplies finger positions, while Steam
        // Input supplies the mapped buttons on a separate, padless device.
        let mut connect = |product, touchpads| {
            desc.vendor = 0x28de;
            desc.product = product;
            desc.touchpads = touchpads;
            let id = attach(&desc);
            assert_ne!(id, 0);
            let js = open(id);
            assert!(!js.is_null());
            assert!(set_axis(js, 4, i16::MIN));
            assert!(set_axis(js, 5, i16::MIN));
            (id, js)
        };
        let mut step = |delay, expected| {
            ms += delay;
            let button = poller.tick(&sdl, true, start + Duration::from_millis(ms));
            assert_eq!(button, expected, "at {ms} ms");
            poller.status()
        };
        let (puck_id, puck) = connect(0x1304, 2);
        let (steam_id, steam) = connect(0x11ff, 0);
        let paired = Status {
            connection: Connection::SteamInput,
            touchpads: true,
            faces: ABXY,
        };
        assert_eq!(step(300, None), paired);
        step(60, None);
        assert!(set_button(steam, 14, true));
        step(10, Some(Button::Right));
        assert!(set_button(steam, 14, false));
        // Even immediately after the D-pad, a right-pad swipe belongs to
        // the same player. A mirrored axis must not generate a second step.
        assert!(set_touch(puck, 1, 0, true, 0.5, 0.2, 1.));
        step(10, None);
        assert!(set_touch(puck, 1, 0, true, 0.5, 0.6, 1.));
        assert_eq!(step(10, Some(Button::Down)), paired);
        assert!(set_axis(steam, 3, i16::MAX));
        step(10, None);
        step(400, None);
        assert!(set_touch(puck, 1, 0, false, 0., 0., 0.));
        step(10, None);
        assert!(set_axis(steam, 3, 0));
        step(10, None);

        // A lost finger source must not confirm a held A or leave the
        // virtual controller stuck waiting for a release that cannot arrive.
        assert!(set_touch(puck, 0, 0, true, 0.5, 0.2, 1.));
        step(10, None);
        assert!(set_button(steam, 0, true));
        step(10, None);
        close(puck);
        assert!(detach(puck_id));
        assert_eq!(
            step(10, None),
            Status {
                connection: Connection::SteamInput,
                touchpads: false,
                faces: ABXY,
            }
        );
        step(80, None);
        assert!(set_button(steam, 0, false));
        step(10, None);
        step(60, None);
        assert!(set_button(steam, 12, true));
        step(10, Some(Button::Down));
        assert!(set_button(steam, 12, false));

        // With two physical controllers there's no safe player assignment.
        let (puck_id, puck) = connect(0x1304, 2);
        let (other_id, other) = connect(0x1304, 2);
        assert!(!step(300, None).touchpads);
        close(other);
        assert!(detach(other_id));
        assert_eq!(step(10, None), paired);
        step(60, None);
        // The physical button must never bypass a Steam remapping, even
        // after the input ownership timeout or Steam disconnecting.
        assert!(set_button(puck, 0, true));
        step(600, None);
        assert!(set_button(steam, 0, true));
        step(10, Some(Button::South));
        close(steam);
        assert!(detach(steam_id));
        assert_eq!(
            step(10, Some(Button::Disconnected)).connection,
            Connection::Valve
        );
        step(300, None);
        assert!(set_button(puck, 0, false));
        step(10, None);
        step(60, None);
        assert!(set_button(puck, 0, true));
        step(10, Some(Button::South));
        close(puck);
        assert!(detach(puck_id));
        step(10, Some(Button::Disconnected));
        drop(poller);
        (sdl.quit)(GAMEPAD);
    }
}
