//! Poll SDL's mapped gamepads without a second video/event loop. SDL is
//! optional. Nothing here handles keyboard or pointer events.
use super::Message;
use async_channel::Sender;
use libloading::Library;
use std::{
    cell::RefCell,
    ffi::{c_char, c_void},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    South,
    East,
    West,
    North,
    Start,
    Back,
    LeftShoulder,
    RightShoulder,
    Disconnected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Unavailable,
    Searching,
    SteamInput,
    Valve,
    Other,
}

impl Connection {
    fn identify(vendor: u16, product: u16) -> Self {
        match (vendor, product) {
            (0x28de, 0x11ff) => Self::SteamInput,
            (0x28de, _) => Self::Valve,
            _ => Self::Other,
        }
    }
}

// SDL_GamepadButton positions. Skip guide, stick clicks and extra buttons.
const ACTIONS: [(i32, Button); 8] = [
    (0, Button::South),
    (1, Button::East),
    (2, Button::West),
    (3, Button::North),
    (4, Button::Back),
    (6, Button::Start),
    (9, Button::LeftShoulder),
    (10, Button::RightShoulder),
];
const DPAD: [(i32, Button); 4] = [
    (11, Button::Up),
    (12, Button::Down),
    (13, Button::Left),
    (14, Button::Right),
];
const PRESS: u16 = 17_000;
const RELEASE: u16 = 10_000;
const REPEAT_DELAY: Duration = Duration::from_millis(360);
const REPEAT_PERIOD: Duration = Duration::from_millis(100);
const SETTLE: Duration = Duration::from_millis(50);

#[derive(Default, Clone, Copy)]
struct Sample {
    bits: u16,
    x: i16,
    y: i16,
}

impl Sample {
    fn pressed(self, index: i32) -> bool {
        self.bits & (1 << index) != 0
    }

    fn direction(self, last: Option<Button>) -> Option<Button> {
        // D-pad wins over a simultaneous axis mapping. Never synthesize
        // two steps for a diagonal or jitter between two neighboring axes.
        if let Some((_, button)) = DPAD.into_iter().find(|(i, _)| self.pressed(*i)) {
            return Some(button);
        }
        let (x, y) = (self.x.unsigned_abs(), self.y.unsigned_abs());
        let horizontal = if self.x < 0 {
            Button::Left
        } else {
            Button::Right
        };
        let vertical = if self.y < 0 { Button::Up } else { Button::Down };
        if last == Some(horizontal) && x > RELEASE && y <= x + 3_000 {
            return last;
        }
        if last == Some(vertical) && y > RELEASE && x <= y + 3_000 {
            return last;
        }
        if x.max(y) < PRESS {
            return None;
        }
        Some(if x > y { horizontal } else { vertical })
    }
}

#[derive(Default)]
struct Navigation {
    neutral_since: Option<Instant>,
    armed: bool,
    previous: u16,
    direction: Option<Button>,
    next: Option<Instant>,
}

impl Navigation {
    fn update(&mut self, sample: Sample, now: Instant) -> Option<Button> {
        if !self.armed {
            // Drivers can report zeroes until the first hardware report. A
            // held confirm must be released before it can ever select a game.
            if sample.bits != 0 || sample.x.unsigned_abs().max(sample.y.unsigned_abs()) > RELEASE {
                self.neutral_since = None;
            } else if now.duration_since(*self.neutral_since.get_or_insert(now)) >= SETTLE {
                self.armed = true;
            }
            return None;
        }
        let edges = sample.bits & !self.previous;
        self.previous = sample.bits;
        let direction = sample.direction(self.direction);
        let changed = direction != self.direction;
        self.direction = direction;

        if let Some((index, button)) = ACTIONS.into_iter().find(|(i, _)| sample.pressed(*i)) {
            // Do not advance the selection underneath a held action, nor
            // choose an arbitrary action from a chord.
            self.next = Some(now + REPEAT_DELAY);
            let single = ACTIONS.iter().filter(|(i, _)| sample.pressed(*i)).count() == 1;
            return (single && edges & (1 << index) != 0).then_some(button);
        }
        let button = direction?;
        if changed {
            self.next = Some(now + REPEAT_DELAY);
        } else if self.next.is_some_and(|time| now >= time) {
            self.next = Some(now + REPEAT_PERIOD);
        } else {
            return None;
        }
        Some(button)
    }
}

// Minimal SDL3 public ABI from SDL_init.h, SDL_gamepad.h and SDL_joystick.h.
// Use only the versioned runtime. Keep it loaded until every handle closes.
type Pad = *mut c_void;
const GAMEPAD: u32 = 0x2000; // SDL_INIT_GAMEPAD (includes joystick and events)

macro_rules! sdl_api {
    ($($field:ident: $symbol:literal => $ty:ty),+ $(,)?) => {
        struct Sdl {
            $($field: $ty,)+
            _lib: Library,
        }

        impl Sdl {
            fn load() -> Option<Self> {
                // SAFETY: load the platform SDL3 ABI and resolve all symbols
                // before initializing. Their lifetimes are tied to _lib.
                unsafe {
                    let lib = Library::new("libSDL3.so.0").ok()?;
                    Some(Self {
                        $($field: *lib.get::<$ty>($symbol).ok()?,)+
                        _lib: lib,
                    })
                }
            }
        }
    }
}
sdl_api! {
    hint: b"SDL_SetHint" => unsafe extern "C" fn(*const c_char,*const c_char) -> bool,
    init: b"SDL_InitSubSystem" => unsafe extern "C" fn(u32) -> bool,
    quit: b"SDL_QuitSubSystem" => unsafe extern "C" fn(u32),
    gamepad_events: b"SDL_SetGamepadEventsEnabled" => unsafe extern "C" fn(bool),
    joystick_events: b"SDL_SetJoystickEventsEnabled" => unsafe extern "C" fn(bool),
    update: b"SDL_UpdateGamepads" => unsafe extern "C" fn(),
    get: b"SDL_GetGamepads" => unsafe extern "C" fn(*mut i32) -> *mut u32,
    free: b"SDL_free" => unsafe extern "C" fn(*mut c_void),
    vendor: b"SDL_GetGamepadVendorForID" => unsafe extern "C" fn(u32) -> u16,
    product: b"SDL_GetGamepadProductForID" => unsafe extern "C" fn(u32) -> u16,
    open: b"SDL_OpenGamepad" => unsafe extern "C" fn(u32) -> Pad,
    close: b"SDL_CloseGamepad" => unsafe extern "C" fn(Pad),
    connected: b"SDL_GamepadConnected" => unsafe extern "C" fn(Pad) -> bool,
    axis: b"SDL_GetGamepadAxis" => unsafe extern "C" fn(Pad,i32) -> i16,
    button: b"SDL_GetGamepadButton" => unsafe extern "C" fn(Pad,i32) -> bool,
}

impl Sdl {
    fn initialize(&self) -> bool {
        // SAFETY: called by start on the main thread before polling begins.
        unsafe {
            (self.hint)(c"SDL_NO_SIGNAL_HANDLERS".as_ptr(), c"1".as_ptr());
            (self.hint)(c"SDL_JOYSTICK_HIDAPI_STEAM".as_ptr(), c"1".as_ptr());
            if !(self.init)(GAMEPAD) {
                return false;
            }
            // We poll the state directly. Do not accumulate events in SDL's
            // queue while GPUI owns the window and input event loop.
            (self.gamepad_events)(false);
            (self.joystick_events)(false);
        }
        true
    }

    fn ids(&self) -> Option<Vec<(u32, Connection)>> {
        // SAFETY: SDL_GetGamepads owns one contiguous array of count IDs,
        // followed by a zero sentinel. Copy it before calling SDL_free.
        unsafe {
            let mut count = 0;
            let ptr = (self.get)(&mut count);
            if ptr.is_null() {
                return None;
            }
            let mut ids: Vec<_> = std::slice::from_raw_parts(ptr, count as usize)
                .iter()
                .map(|&id| {
                    (
                        id,
                        Connection::identify((self.vendor)(id), (self.product)(id)),
                    )
                })
                .collect();
            (self.free)(ptr.cast());
            // Try the Steam Input mapping before opening its physical pad.
            ids.sort_by_key(|(_, kind)| *kind != Connection::SteamInput);
            Some(ids)
        }
    }
}

struct Device<'a> {
    sdl: &'a Sdl,
    id: u32,
    kind: Connection,
    handle: Pad,
    navigation: Navigation,
}
impl Drop for Device<'_> {
    fn drop(&mut self) {
        // SAFETY: exactly one close per successful open, on the polling thread.
        unsafe { (self.sdl.close)(self.handle) };
    }
}
impl Device<'_> {
    fn sample(&self) -> Sample {
        // SAFETY: this thread owns the non-null open handle. The axis and
        // button constants are from SDL_GamepadAxis and SDL_GamepadButton.
        unsafe {
            let mut bits = 0;
            for (index, _) in ACTIONS.iter().chain(&DPAD) {
                if (self.sdl.button)(self.handle, *index) {
                    bits |= 1 << index;
                }
            }
            Sample {
                bits,
                x: (self.sdl.axis)(self.handle, 0),
                y: (self.sdl.axis)(self.handle, 1),
            }
        }
    }
}

#[derive(Default)]
struct Poller<'a> {
    devices: Vec<Device<'a>>,
    owner: Option<(u32, Instant)>,
    next_scan: Option<Instant>,
}

impl<'a> Poller<'a> {
    fn has_steam_input(&self) -> bool {
        self.devices
            .iter()
            .any(|d| d.kind == Connection::SteamInput)
    }

    fn connection(&self) -> Connection {
        // A dormant Steam pad can coexist with a different controller.
        // Report the device that actually sent the last accepted action.
        if let Some((id, _)) = self.owner
            && let Some(pad) = self.devices.iter().find(|d| d.id == id)
        {
            pad.kind
        } else if self.has_steam_input() {
            Connection::SteamInput
        } else {
            self.devices
                .first()
                .map_or(Connection::Searching, |d| d.kind)
        }
    }

    fn tick(&mut self, sdl: &'a Sdl, active: bool, now: Instant) -> Option<Button> {
        if !active {
            // Release the physical controllers to Steam or a running game.
            // On return, every held control must become neutral again.
            self.devices.clear();
            self.next_scan = None;
            return None;
        }
        // SAFETY: SDL_UpdateGamepads and the gamepad queries support polling
        // on any thread. The worker is joined before SDL is shut down.
        unsafe { (sdl.update)() };
        self.devices
            .retain(|pad| unsafe { (sdl.connected)(pad.handle) });
        if self.next_scan.is_none_or(|deadline| now >= deadline) {
            self.next_scan = Some(now + Duration::from_millis(250));
            let ids = sdl.ids()?;
            self.devices
                .retain(|device| ids.contains(&(device.id, device.kind)));
            for (id, kind) in ids {
                if self.devices.iter().any(|device| device.id == id)
                    || (kind == Connection::Valve && self.has_steam_input())
                {
                    continue;
                }
                // SAFETY: the ID was returned by SDL. A disappearing gamepad
                // returns NULL, which is never retained or queried.
                let handle = unsafe { (sdl.open)(id) };
                if !handle.is_null() {
                    // Keep the physical fallback when the virtual device is
                    // advertised but can't be opened by the current user.
                    if kind == Connection::SteamInput {
                        self.devices.retain(|d| d.kind != Connection::Valve);
                    }
                    self.devices.push(Device {
                        sdl,
                        id,
                        kind,
                        handle,
                        navigation: Navigation::default(),
                    });
                }
            }
        }
        if self
            .owner
            .is_some_and(|(id, _)| !self.devices.iter().any(|pad| pad.id == id))
        {
            self.owner = None;
            return Some(Button::Disconnected);
        }
        let mut action = None;
        for pad in &mut self.devices {
            let sample = pad.sample();
            if let Some(button) = pad.navigation.update(sample, now) {
                // Drain all state changes but let only one controller act at a
                // time, including when a remapper duplicates physical input.
                if action.is_some()
                    || self.owner.is_some_and(|(id, time)| {
                        id != pad.id && now.duration_since(time) < Duration::from_millis(500)
                    })
                {
                    continue;
                }
                self.owner = Some((pad.id, now));
                action = Some(button);
            }
        }
        action
    }
}

struct Runtime {
    sdl: Arc<Sdl>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
        // SAFETY: only the main thread owns Runtime. The worker has
        // released all handles and exited before SDL subsystem shutdown.
        unsafe { (self.sdl.quit)(GAMEPAD) };
    }
}

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
}

/// Call on the desktop's main thread after opening the window.
pub fn start(active: Arc<AtomicBool>, tx: Sender<Message>) {
    RUNTIME.with(|runtime| {
        drop(runtime.take());
        let Some(api) = Sdl::load().filter(Sdl::initialize) else {
            return;
        };
        let sdl = Arc::new(api);
        let stop = Arc::new(AtomicBool::new(false));
        let api = sdl.clone();
        let quit = stop.clone();
        let worker = thread::Builder::new()
            .name("gamepad".into())
            .spawn(move || {
                let mut poller = Poller::default();
                let mut last = None;
                while !tx.is_closed() && !quit.load(Ordering::Acquire) {
                    let focused = active.load(Ordering::Acquire);
                    if let Some(button) = poller.tick(&api, focused, Instant::now())
                        && active.load(Ordering::Acquire)
                    {
                        let _ = tx.try_send(Message::Gamepad(button));
                    }
                    let connection = poller.connection();
                    if focused && Some(connection) != last {
                        let _ = tx.try_send(Message::Connection(connection));
                        last = Some(connection);
                    }
                    let delay = if !focused {
                        25
                    } else if poller.devices.is_empty() {
                        80
                    } else {
                        8
                    };
                    thread::park_timeout(Duration::from_millis(delay));
                }
            });
        if let Ok(worker) = worker {
            runtime.replace(Some(Runtime {
                sdl,
                stop,
                worker: Some(worker),
            }));
        } else {
            // SAFETY: initialization succeeded but no polling thread exists.
            unsafe { (sdl.quit)(GAMEPAD) };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut read =
            |ms, x, y, bits| nav.update(Sample { x, y, bits }, start + Duration::from_millis(ms));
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

    // SDL_VirtualJoystickDesc from SDL3/SDL_joystick.h. All optional
    // touchpad, sensor, userdata and callback pointers are NULL.
    #[repr(C)]
    struct VirtualPad {
        version: u32,
        kind: u16,
        padding: u16,
        vendor: u16,
        product: u16,
        axes: u16,
        buttons: u16,
        unused: [u16; 6],
        button_mask: u32,
        axis_mask: u32,
        name: *const c_char,
        unused_pointers: [*const c_void; 11],
    }

    #[test]
    fn sdl_virtual_pad_hotplug_focus_loss_and_reconnect() {
        // Skip on hosts without the optional SDL3 runtime. Keep this probe
        // independent of real hardware and don't open a user's controllers.
        let Some(sdl) = Sdl::load() else { return };
        // SAFETY: the function signatures and descriptor follow SDL 3.2+.
        // Use a single virtual joystick, explicitly closed before teardown.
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
                .get::<unsafe extern "C" fn(Pad, i32, bool) -> bool>(
                    b"SDL_SetJoystickVirtualButton",
                )
                .unwrap();
            let set_axis = lib
                .get::<unsafe extern "C" fn(Pad, i32, i16) -> bool>(b"SDL_SetJoystickVirtualAxis")
                .unwrap();
            let desc = VirtualPad {
                version: size_of::<VirtualPad>() as u32,
                kind: 1,
                padding: 0,
                vendor: 0,
                product: 0,
                axes: 2,
                buttons: 15,
                unused: [0; 6],
                button_mask: 0x7fff,
                axis_mask: 3,
                name: c"Cartridges test".as_ptr(),
                unused_pointers: [std::ptr::null(); 11],
            };
            let start = Instant::now();
            let mut poller = Poller::default();
            let mut ms = 0;
            let mut tick = |active, delay| {
                ms += delay;
                poller.tick(&sdl, active, start + Duration::from_millis(ms))
            };
            assert_eq!(tick(true, 0), None);
            for _ in 0..2 {
                let id = attach(&desc);
                assert_ne!(id, 0);
                let js = open(id);
                assert!(!js.is_null());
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
                close(js);
                assert!(detach(id));
                assert_eq!(tick(true, 10), Some(Button::Disconnected));
                assert_eq!(tick(true, 10), None);
            }
            drop(poller);
            (sdl.quit)(GAMEPAD);
        }
    }
}
