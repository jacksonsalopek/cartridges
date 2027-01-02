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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    /// Signed vertical travel in logical pixels, positive down.
    Scroll(f32),
    South,
    East,
    West,
    North,
    Start,
    Back,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub connection: Connection,
    pub touchpads: bool,
    pub faces: [&'static str; 4],
}

// SDL's positions stay the same even on pads with different printed labels.
// Keep names for spoken hints and draw the corresponding glyphs in the UI.
pub const ABXY: [&str; 4] = ["A", "B", "X", "Y"];

fn face_labels(labels: [i32; 4]) -> [&'static str; 4] {
    std::array::from_fn(|i| match labels[i] {
        1..=4 => ABXY[labels[i] as usize - 1],
        5 => "Cross",
        6 => "Circle",
        7 => "Square",
        8 => "Triangle",
        _ => ABXY[i],
    })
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
const TRIGGER_PRESS: i16 = 20_000;
const TRIGGER_RELEASE: i16 = 8_000;
const REPEAT_DELAY: Duration = Duration::from_millis(360);
const REPEAT_PERIOD: Duration = Duration::from_millis(100);
const SETTLE: Duration = Duration::from_millis(50);
const SCROLL_SPEED: f32 = 960.;

#[derive(Default, Clone, Copy)]
struct Sample {
    bits: u16,
    sticks: [[i16; 2]; 2],
    triggers: [i16; 2],
    touch: Touch,
}

impl Sample {
    fn pressed(self, index: i32) -> bool {
        self.bits & (1 << index) != 0
    }

    fn neutral(self) -> bool {
        self.bits == 0
            && self
                .sticks
                .into_iter()
                .flatten()
                .all(|v| v.unsigned_abs() <= RELEASE)
            && self.triggers.into_iter().all(|v| v <= TRIGGER_RELEASE)
            && matches!(self.touch, Touch::None)
    }

    fn direction(self, last: Option<Button>) -> Option<Button> {
        // D-pad and left stick share one repeat clock.
        if let Some((_, button)) = DPAD.into_iter().find(|(i, _)| self.pressed(*i)) {
            return Some(button);
        }
        let [sx, sy] = self.sticks[0];
        let (x, y) = (sx.unsigned_abs(), sy.unsigned_abs());
        let horizontal = if sx < 0 { Button::Left } else { Button::Right };
        let vertical = if sy < 0 { Button::Up } else { Button::Down };
        if last == Some(horizontal) && x > RELEASE && y <= x + 3_000 {
            return last;
        }
        if last == Some(vertical) && y > RELEASE && x <= y + 3_000 {
            return last;
        }
        (x.max(y) >= PRESS).then_some(if x > y { horizontal } else { vertical })
    }

    fn scroll(self, elapsed: Duration) -> Option<Button> {
        let y = f32::from(self.sticks[1][1]);
        let dead_zone = f32::from(RELEASE);
        if y.abs() <= dead_zone {
            return None;
        }
        // Integrate every poll so a small tilt allows fine positioning.
        // Cap missed time to avoid jumps after a delayed hardware report.
        let tilt = (y.abs() - dead_zone) / (32768. - dead_zone);
        let speed = SCROLL_SPEED * tilt.powi(2) * y.signum();
        Some(Button::Scroll(speed * elapsed.as_secs_f32().min(0.032)))
    }
}

#[derive(Clone, Copy)]
struct Finger {
    pad: i32,
    index: i32,
    x: f32,
    y: f32,
}

#[derive(Default, Clone, Copy)]
enum Touch {
    #[default]
    None,
    One(Finger),
    Ambiguous,
}

#[derive(Default)]
enum Swipe {
    #[default]
    Idle,
    Tracking(Finger, Instant),
    Blocked,
}

impl Swipe {
    // One step per fifth of the pad. A longer drag can take more steps, but
    // a resting finger, a tap or two contacts can never press a button.
    fn update(&mut self, touch: Touch, now: Instant) -> Option<Button> {
        let Touch::One(current) = touch else {
            *self = Self::Blocked;
            return None;
        };
        match self {
            Self::Idle => *self = Self::Tracking(current, now),
            Self::Tracking(start, next) => {
                if (start.pad, start.index) != (current.pad, current.index) {
                    *self = Self::Blocked;
                    return None;
                }
                let dx = current.x - start.x;
                let dy = current.y - start.y;
                if now < *next || dx.abs().max(dy.abs()) < 0.20 {
                    return None;
                }
                *start = current;
                *next = now + REPEAT_PERIOD;
                return Some(if dx.abs() > dy.abs() {
                    if dx < 0. { Button::Left } else { Button::Right }
                } else if dy < 0. {
                    Button::Up
                } else {
                    Button::Down
                });
            }
            Self::Blocked => {}
        }
        None
    }
}

#[derive(Default)]
struct Navigation {
    neutral_since: Option<Instant>,
    armed: bool,
    previous: u16,
    triggers: [bool; 2],
    swipe: Swipe,
    direction: Option<Button>,
    next: Option<Instant>,
    last_sample: Option<Instant>,
}

impl Navigation {
    fn update(&mut self, sample: Sample, now: Instant) -> Option<Button> {
        let elapsed = now - self.last_sample.replace(now).unwrap_or(now);
        if !self.armed {
            // Drivers can report zeroes until the first hardware report. A
            // held confirm must be released before it can ever select a game.
            if !sample.neutral() {
                self.neutral_since = None;
            } else if now.duration_since(*self.neutral_since.get_or_insert(now)) >= SETTLE {
                self.armed = true;
            }
            return None;
        }

        // SDL maps both triggers to 0..32767. Latch each until released,
        // including presses suppressed as part of a chord or gesture.
        let old = self.triggers;
        for (pressed, value) in self.triggers.iter_mut().zip(sample.triggers) {
            *pressed = if *pressed {
                value > TRIGGER_RELEASE
            } else {
                value >= TRIGGER_PRESS
            };
        }
        let edges = sample.bits & !self.previous;
        self.previous = sample.bits;
        let mut actions = ACTIONS
            .into_iter()
            .filter(|(i, _)| sample.pressed(*i))
            .map(|(i, button)| (button, edges & (1 << i) != 0))
            .chain(
                [Button::LeftTrigger, Button::RightTrigger]
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| self.triggers[*i])
                    .map(|(i, button)| (button, !old[i])),
            );
        let action = actions.next();
        let direction = sample.direction(self.direction);
        let changed = direction != self.direction;
        self.direction = direction;

        // Some mappings mirror a touch on a stick. Ignore those axes until
        // both the contact and its mirrored direction have been released.
        if !matches!(sample.touch, Touch::None) {
            self.next = None;
            if action.is_some() {
                self.swipe = Swipe::Blocked;
                return None;
            }
            return self.swipe.update(sample.touch, now);
        }
        if !matches!(self.swipe, Swipe::Idle) {
            // Drain the release report too. A remapped click on finger-up
            // must not activate the game we just navigated to.
            self.swipe = if direction.is_some()
                || sample.sticks[1].iter().any(|v| v.unsigned_abs() > RELEASE)
            {
                Swipe::Blocked
            } else {
                Swipe::Idle
            };
            return None;
        }
        if let Some((button, fresh)) = action {
            // Do not advance the selection underneath a held action, nor
            // choose an arbitrary action from a chord.
            self.next = Some(now + REPEAT_DELAY);
            return (fresh && actions.next().is_none()).then_some(button);
        }
        let Some(button) = direction else {
            return sample.scroll(elapsed);
        };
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

#[repr(C)]
struct Guid {
    data: [u8; 16],
}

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
    guid: b"SDL_GetJoystickGUIDForID" => unsafe extern "C" fn(u32) -> Guid,
    guid_info: b"SDL_GetJoystickGUIDInfo" => unsafe extern "C" fn(Guid,*mut u16,*mut u16,*mut u16,*mut u16),
    open: b"SDL_OpenGamepad" => unsafe extern "C" fn(u32) -> Pad,
    close: b"SDL_CloseGamepad" => unsafe extern "C" fn(Pad),
    connected: b"SDL_GamepadConnected" => unsafe extern "C" fn(Pad) -> bool,
    axis: b"SDL_GetGamepadAxis" => unsafe extern "C" fn(Pad,i32) -> i16,
    button: b"SDL_GetGamepadButton" => unsafe extern "C" fn(Pad,i32) -> bool,
    touchpads: b"SDL_GetNumGamepadTouchpads" => unsafe extern "C" fn(Pad) -> i32,
    fingers: b"SDL_GetNumGamepadTouchpadFingers" => unsafe extern "C" fn(Pad, i32) -> i32,
    finger: b"SDL_GetGamepadTouchpadFinger" => unsafe extern "C" fn(Pad,i32,i32,*mut bool,*mut f32,*mut f32,*mut f32) -> bool,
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
            let ids = std::slice::from_raw_parts(ptr, count as usize)
                .iter()
                .map(|&id| {
                    // SDL's vendor/product getters can substitute the original
                    // controller's IDs for Steam Input. Identify the actual
                    // virtual device from its joystick GUID instead.
                    let (mut vendor, mut product) = (0, 0);
                    (self.guid_info)(
                        (self.guid)(id),
                        &mut vendor,
                        &mut product,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    );
                    (id, Connection::identify(vendor, product))
                })
                .collect();
            (self.free)(ptr.cast());
            Some(ids)
        }
    }
}

struct Device<'a> {
    sdl: &'a Sdl,
    id: u32,
    kind: Connection,
    handle: Pad,
    fingers: [i32; 2],
    faces: [&'static str; 4],
    navigation: Navigation,
}
impl Drop for Device<'_> {
    fn drop(&mut self) {
        // SAFETY: exactly one close per successful open, on the polling thread.
        unsafe { (self.sdl.close)(self.handle) };
    }
}
impl Device<'_> {
    fn has_touchpads(&self) -> bool {
        self.fingers != [0; 2]
    }

    fn touch(&self) -> Touch {
        let mut touch = Touch::None;
        for (pad, count) in self.fingers.into_iter().enumerate() {
            let pad = pad as i32;
            for index in 0..count {
                let (mut down, mut x, mut y) = (false, 0., 0.);
                // SAFETY: the handle is open, indices come from SDL, pressure is optional.
                let valid = unsafe {
                    (self.sdl.finger)(
                        self.handle,
                        pad,
                        index,
                        &mut down,
                        &mut x,
                        &mut y,
                        std::ptr::null_mut(),
                    )
                };
                if !valid {
                    // A failed read is not proof of release or neutral input.
                    return Touch::Ambiguous;
                }
                if !down {
                    continue;
                }
                if !matches!(touch, Touch::None)
                    || !(0.0..=1.).contains(&x)
                    || !(0.0..=1.).contains(&y)
                {
                    return Touch::Ambiguous;
                }
                touch = Touch::One(Finger { pad, index, x, y });
            }
        }
        touch
    }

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
            let pair = |i| {
                [
                    (self.sdl.axis)(self.handle, i),
                    (self.sdl.axis)(self.handle, i + 1),
                ]
            };
            Sample {
                bits,
                sticks: [pair(0), pair(2)],
                triggers: pair(4),
                touch: self.touch(),
            }
        }
    }
}

#[derive(Default)]
struct Poller<'a> {
    devices: Vec<Device<'a>>,
    owner: Option<(u32, Instant)>,
    steam_touch_id: Option<u32>,
    next_scan: Option<Instant>,
}

impl<'a> Poller<'a> {
    fn steam_input(&self) -> Option<&Device<'a>> {
        self.devices
            .iter()
            .find(|d| d.kind == Connection::SteamInput)
    }

    // Steam Input's Xbox-style mapping typically has no finger data. Only
    // combine devices when there is a single unambiguous pair. SDL's device
    // order is not a player assignment.
    fn steam_touchpad(&self) -> Option<&Device<'a>> {
        let mut mapped = self
            .devices
            .iter()
            .filter(|d| d.kind == Connection::SteamInput);
        if mapped.next()?.has_touchpads() || mapped.next().is_some() {
            return None;
        }
        let mut physical = self
            .devices
            .iter()
            .filter(|d| d.kind == Connection::Valve && d.has_touchpads());
        let pad = physical.next()?;
        physical.next().is_none().then_some(pad)
    }

    fn status(&self) -> Status {
        // A dormant Steam pad can coexist with a different controller.
        // Report the device that actually sent the last accepted action.
        let current = self
            .owner
            .and_then(|(id, _)| self.devices.iter().find(|d| d.id == id))
            .or_else(|| self.steam_input())
            .or_else(|| self.devices.first());
        Status {
            connection: current.map_or(Connection::Searching, |d| d.kind),
            faces: current.map_or(ABXY, |d| d.faces),
            touchpads: current.is_some_and(|d| {
                d.has_touchpads()
                    || (d.kind == Connection::SteamInput && self.steam_touch_id.is_some())
            }),
        }
    }

    fn scan(&mut self, sdl: &'a Sdl) {
        let Some(ids) = sdl.ids() else { return };
        self.devices
            .retain(|device| ids.contains(&(device.id, device.kind)));
        for (id, kind) in ids {
            if self.devices.iter().any(|device| device.id == id) {
                continue;
            }
            // SAFETY: the ID was returned by SDL. A disappearing gamepad
            // returns NULL, which is never retained or queried.
            let handle = unsafe { (sdl.open)(id) };
            if handle.is_null() {
                continue;
            }
            // The Steam Controller has two pads. Cache the supported
            // finger counts once, with bounded work per poll.
            let mut fingers = [0; 2];
            let faces;
            // SAFETY: the handle was successfully opened above.
            unsafe {
                // Optional, once per connection. Query the four face button
                // positions only, in SDL's South, East, West, North order.
                type Label = unsafe extern "C" fn(Pad, i32) -> i32;
                faces = sdl
                    ._lib
                    .get::<Label>(b"SDL_GetGamepadButtonLabel")
                    .map_or(ABXY, |label| {
                        face_labels(std::array::from_fn(|i| label(handle, i as i32)))
                    });
                for pad in 0..(sdl.touchpads)(handle).min(2) {
                    fingers[pad as usize] = (sdl.fingers)(handle, pad).clamp(0, 2);
                }
            }
            self.devices.push(Device {
                sdl,
                id,
                kind,
                handle,
                fingers,
                faces,
                navigation: Navigation::default(),
            });
        }
    }

    fn tick(&mut self, sdl: &'a Sdl, active: bool, now: Instant) -> Option<Button> {
        if !active {
            // Release the physical controllers to Steam or a running game.
            // On return, every held control must become neutral again.
            self.devices.clear();
            self.steam_touch_id = None;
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
            self.scan(sdl);
        }
        let steam = self.steam_input().is_some();
        let shadowed = |pad: &Device| steam && pad.kind == Connection::Valve;
        let mut action = None;
        if self.owner.is_some_and(|(id, _)| {
            !self
                .devices
                .iter()
                .any(|pad| pad.id == id && !shadowed(pad))
        }) {
            self.owner = None;
            action = Some(Button::Disconnected);
        }
        let source = self.steam_touchpad();
        let touch_id = source.map(|pad| pad.id);
        let touch = source.map(Device::touch);
        let changed = self.steam_touch_id != touch_id;
        self.steam_touch_id = touch_id;
        for pad in &mut self.devices {
            if shadowed(pad) {
                // Never replay physical buttons. Require neutral again if
                // Steam goes away and this becomes a standalone gamepad.
                pad.navigation = Navigation::default();
                continue;
            }
            let mut sample = pad.sample();
            if pad.kind == Connection::SteamInput {
                if changed {
                    pad.navigation = Navigation::default();
                }
                if let Some(touch) = touch {
                    // One gesture, repeat clock and owner for both streams.
                    sample.touch = touch;
                }
            }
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
                    let action = poller.tick(&api, focused, Instant::now());
                    let status = poller.status();
                    if focused && Some(status) != last {
                        let _ = tx.try_send(Message::Connection(status));
                        last = Some(status);
                    }
                    if let Some(button) = action
                        && active.load(Ordering::Acquire)
                    {
                        let _ = tx.try_send(Message::Gamepad(button));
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
mod tests;
