//! Typed provider handoffs and observed local processes. No command strings
//! cross this boundary. Only an observed process exit can finish a session.
use crate::model::{Event, Game, Id, Outcome, Profile, Source, Target, now, uid};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

// SDL 3.4 reads this switch via getenv, bypassing SDL_SetHint. Keep
// Cartridges' default out of games and store clients it starts.
const STEAM_PAD: &str = "SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD";
static DEFAULTED_STEAM_PAD: AtomicBool = AtomicBool::new(false);

/// Opt in to Steam Input when the desktop session has no preference.
///
/// # Safety
/// Call only from single-threaded startup, before starting GPUI or any workers.
pub unsafe fn enable_steam_input() {
    if std::env::var_os(STEAM_PAD).is_none() {
        // SAFETY: caller guarantees exclusive access to the process environment.
        unsafe { std::env::set_var(STEAM_PAD, "1") };
        DEFAULTED_STEAM_PAD.store(true, Ordering::Relaxed);
    }
}

/// Quote removal is the only shell-like feature. Catch constructs that a
/// user would otherwise expect their shell to interpret, including comments.
pub fn parse_args(input: &str) -> Result<Vec<String>> {
    let mut quote = None;
    let mut chars = input.chars();
    ensure!(
        !input.contains(['\n', '\r', '\0']),
        "Enter arguments on one line"
    );
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (_, '\\') => {
                chars.next().context("Incomplete escape in arguments")?;
            }
            (_, '$' | '\u{60}')
            | (None, ';' | '|' | '<' | '>' | '&' | '(' | ')' | '*' | '?' | '[' | '~' | '#') => {
                bail!("Shell syntax is unsupported. Use single quotes for literal characters.")
            }
            _ => {}
        }
    }
    shell_words::split(input).context("Close the quote in the argument list")
}

pub(crate) fn decimal(id: &str) -> bool {
    !id.starts_with('0') && id.bytes().all(|x| x.is_ascii_digit()) && id.parse::<i64>().is_ok()
}

pub(crate) fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !matches!(id, "." | "..")
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

/// No caller supplies a scheme, a URL, or a command to the desktop handler.
fn uri(target: &Target) -> Result<String> {
    match target {
        Target::Steam(id) if decimal(id) && id.parse::<u32>().is_ok() => {
            Ok(format!("steam://rungameid/{id}"))
        }
        Target::Lutris(id) if decimal(id) => Ok(format!("lutris:rungameid/{id}")),
        Target::Heroic { store, id }
            if matches!(store.as_str(), "legendary" | "gog" | "nile" | "sideload")
                && safe_id(id) =>
        {
            Ok(format!("heroic://launch/{store}/{id}"))
        }
        Target::Itch(key) => {
            let (game, upload) = key
                .split_once(':')
                .map_or((key.as_str(), None), |(g, u)| (g, Some(u)));
            ensure!(
                decimal(game) && upload.is_none_or(decimal),
                "Invalid itch.io identifier"
            );
            let extra = upload
                .map(|id| format!("&upload_id={id}"))
                .unwrap_or_default();
            Ok(format!("itch://install?game_id={game}{extra}&launch"))
        }
        Target::Review(_) => {
            bail!("Review this imported command and choose an executable in Edit Game")
        }
        Target::Unsupported => {
            bail!("This source is unsupported. Choose an executable in Edit Game")
        }
        _ => bail!("Invalid source identifier. Rescan the source or edit the game"),
    }
}

const RETROARCH_APP: &str = "org.libretro.RetroArch";
const CORE_DIRS: &[&str] = &[
    "/usr/lib/libretro",
    "/usr/lib64/libretro",
    "/usr/local/lib/libretro",
    "/usr/lib/x86_64-linux-gnu/libretro",
    "/usr/lib/aarch64-linux-gnu/libretro",
    "/usr/lib/i386-linux-gnu/libretro",
];

fn absolute_file(path: &Path) -> bool {
    path.is_absolute()
        && path.file_name().is_some()
        && path.components().all(|c| {
            matches!(
                c,
                std::path::Component::RootDir | std::path::Component::Normal(_)
            )
        })
        && path
            .to_str()
            .is_some_and(|s| !s.chars().any(char::is_control))
}

fn core_name(core: &Path) -> Option<&str> {
    let name = core.file_name()?.to_str()?.strip_suffix("_libretro.so")?;
    (!name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c)))
    .then_some(name)
}

// These checks do not replace a fresh playlist lookup. In particular, a
// playlist can name an arbitrary shared library, which loads code in-process
// in the emulator. Only named cores under the selected profile or system
// libretro installations are eligible. Resolve parent links as well.
pub(crate) fn retroarch_files(root: &Path, core: &Path, rom: &Path) -> bool {
    let root = if root.ends_with("retroarch.cfg") && root.is_file() {
        let Some(dir) = root.parent() else {
            return false;
        };
        dir
    } else {
        root
    };
    if !root.is_absolute()
        || !absolute_file(rom)
        || !absolute_file(core)
        || core_name(core).is_none()
        || !rom.symlink_metadata().is_ok_and(|m| m.is_file())
        || !core
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o002 == 0)
    {
        return false;
    }
    let configured = root.join("cores");
    let (Ok(real), Ok(root)) = (core.canonicalize(), root.canonicalize()) else {
        return false;
    };
    let Some(dir) = real.parent() else {
        return false;
    };
    let system = |p: &Path| CORE_DIRS.iter().any(|d| p == Path::new(d));
    let own = root.join("cores");
    (dir == own && core.parent().is_some_and(|p| p == own || p == configured))
        || (system(dir) && core.parent().is_some_and(system))
}

fn flatpak_id(id: &str) -> bool {
    let mut parts = id.split('.').peekable();
    let mut count = 0;
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        if !part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || (last && c == b'-'))
        {
            return false;
        }
        count += 1;
    }
    (3..).contains(&count) && id.len() <= 255
}

fn key_file(path: &Path) -> Option<glib::KeyFile> {
    const MAX: u64 = 1024 * 1024;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX || meta.permissions().mode() & 0o002 != 0 {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > MAX as usize || text.contains('\0') {
        return None;
    }
    let data = glib::KeyFile::new();
    data.load_from_data(&text, glib::KeyFileFlags::NONE).ok()?;
    Some(data)
}

// Only validate the exact installed desktop file. GIO, never Cartridges,
// interprets the Exec field, field codes and D-Bus activation settings.
fn desktop_game(path: &Path, user_data: &Path) -> bool {
    const GROUP: &str = "Desktop Entry";
    let Some(dir) = path.parent() else {
        return false;
    };
    let Some(data) = dir.parent() else {
        return false;
    };
    if !absolute_file(path)
        || path.extension().is_none_or(|e| e != "desktop")
        || !dir.ends_with("applications")
        || !(data == user_data
            || data == Path::new("/usr/share")
            || data == Path::new("/usr/local/share"))
        || !data.canonicalize().is_ok_and(|base| {
            dir.canonicalize()
                .is_ok_and(|p| p == base.join("applications"))
        })
    {
        return false;
    }
    let Some(file) = key_file(path) else {
        return false;
    };
    let Ok(keys) = file.keys(GROUP) else {
        return false;
    };
    let mut seen = std::collections::HashSet::new();
    if keys.iter().any(|k| !seen.insert(k.as_str()))
        || (seen.contains("Hidden") && file.boolean(GROUP, "Hidden") != Ok(false))
        || (seen.contains("TryExec")
            && !file.string(GROUP, "TryExec").is_ok_and(|exec| {
                let name = Path::new(exec.as_str());
                (name.is_absolute() || name.components().count() == 1)
                    && glib::find_program_in_path(name).is_some_and(|path| path.is_file())
            }))
    {
        return false;
    }
    file.string(GROUP, "Type").is_ok_and(|v| v == "Application")
        && file
            .string(GROUP, "Name")
            .is_ok_and(|v| !v.trim().is_empty())
        && file
            .string(GROUP, "Exec")
            .is_ok_and(|v| !v.trim().is_empty())
        && file
            .string_list(GROUP, "Categories")
            .is_ok_and(|categories| categories.iter().any(|c| c.as_str() == "Game"))
}

// Never run a discovered executable to inspect a legacy application. Current
// and active are Flatpak-managed links into the app's own deployment.
fn deployment(id: &str, base: &Path) -> bool {
    if !flatpak_id(id) {
        return false;
    }
    let Ok(base) = base.canonicalize() else {
        return false;
    };
    let dir = base.join("app").join(id);
    let Ok(file) = dir.join("current/active/metadata").canonicalize() else {
        return false;
    };
    file.starts_with(&dir)
        && file.ends_with("metadata")
        && key_file(&file)
            .and_then(|data| data.string("Application", "name").ok())
            .is_some_and(|name| name == id)
}

/// Only Desktop and Flatpak legacy entries can be verified from the installed
/// application records alone. No commands, including flatpak info, run here.
pub fn installed(target: &Target) -> bool {
    match target {
        Target::Desktop(path) => desktop_game(path, &glib::user_data_dir()),
        Target::Flatpak(id) => {
            deployment(id, &glib::user_data_dir().join("flatpak"))
                || deployment(id, Path::new("/var/lib/flatpak"))
        }
        _ => false,
    }
}

/// Used by Edit Game and checked again immediately before dispatch.
pub fn validate(target: &Target) -> Result<()> {
    if let Target::RetroArch { core, rom, .. } = target {
        ensure!(
            absolute_file(core) && core_name(core).is_some() && absolute_file(rom),
            "Invalid RetroArch core or content path"
        );
    } else if matches!(target, Target::Desktop(_) | Target::Flatpak(_)) {
        ensure!(
            installed(target),
            "Game is not installed or its application record is invalid"
        );
    } else if let Target::Manual { exe, args, cwd } = target {
        ensure!(
            exe.is_absolute(),
            "Choose an absolute path to an executable"
        );
        let file = exe
            .metadata()
            .context("Executable not found or inaccessible")?;
        ensure!(
            file.is_file() && file.permissions().mode() & 0o111 != 0,
            "Choose an executable file with run permission"
        );
        ensure!(
            args.iter().all(|arg| !arg.contains('\0')),
            "Arguments cannot contain NUL"
        );
        ensure!(
            cwd.as_ref()
                .is_none_or(|dir| dir.is_absolute() && dir.is_dir()),
            "Choose an existing working directory"
        );
    } else {
        uri(target)?;
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct Coordinator {
    active: HashMap<Id, Attempt>,
}

#[derive(Debug)]
struct Attempt {
    id: Id,
    evidence: Evidence,
    running: bool,
}

impl Coordinator {
    pub fn pending(&self, game: &str) -> bool {
        self.active.get(game).is_some_and(|a| !a.running)
    }

    pub fn running(&self, game: &str) -> bool {
        self.active.get(game).is_some_and(|a| a.running)
    }

    /// Record the returned request synchronously. Deliver subsequent events
    /// back to the owner of this coordinator and gate them through accept.
    pub fn start(&mut self, game: &Game, send: impl Fn(Event) + Send + 'static) -> Result<Event> {
        self.start_with_profile(game, None, send)
    }

    /// The itch protocol can offer installation when a target has disappeared.
    /// Supply the current profile so a worker can check the exact cave first.
    pub fn start_with_profile(
        &mut self,
        game: &Game,
        profile: Option<&Profile>,
        send: impl Fn(Event) + Send + 'static,
    ) -> Result<Event> {
        self.start_recorded(game, profile, |_| Ok(true), send)
    }

    /// Reserve the attempt in the library before a provider sees the request.
    /// A rejected or failed write leaves no pending state or external process.
    pub fn start_recorded(
        &mut self,
        game: &Game,
        profile: Option<&Profile>,
        register: impl FnOnce(&Event) -> Result<bool>,
        send: impl Fn(Event) + Send + 'static,
    ) -> Result<Event> {
        self.start_with(
            game,
            profile,
            register,
            send,
            "xdg-open".into(),
            Duration::from_secs(15),
        )
    }

    fn start_with(
        &mut self,
        game: &Game,
        profile: Option<&Profile>,
        register: impl FnOnce(&Event) -> Result<bool>,
        send: impl Fn(Event) + Send + 'static,
        opener: PathBuf,
        timeout: Duration,
    ) -> Result<Event> {
        ensure!(
            !self.active.contains_key(&game.id),
            "Game is already starting or running"
        );
        ensure!(
            game.entry.available || matches!(game.prefs.target, Some(Target::Manual { .. })),
            "Game is unavailable. Locate it or rescan its source"
        );
        let target = game.target().clone();
        let required = match target {
            Target::Itch(_) => Some(Source::Itch),
            Target::RetroArch { .. } => Some(Source::RetroArch),
            _ => None,
        };
        let lookup = if let Some(source) = required {
            let profile = profile
                .filter(|p| {
                    game.entry.source == source
                        && p.source == source
                        && p.id == game.entry.profile
                        && p.enabled
                })
                .with_context(|| {
                    format!(
                        "Locate the {} profile and rescan before launching",
                        source.label()
                    )
                })?;
            Some((profile.clone(), game.entry.key.clone()))
        } else {
            None
        };
        let gpu = game.prefs.gpu;
        let request = Event {
            game: game.id.clone(),
            attempt: uid(),
            at: now(),
            outcome: Outcome::Requested,
        };
        let base = request.clone();
        let attempt = Attempt {
            id: request.attempt.clone(),
            evidence: Evidence::for_target(&target),
            running: false,
        };
        // Allocate the worker before recording a request. Dropping the
        // sender on a database error cancels it before any launch work.
        let (release, permit) = mpsc::channel();
        thread::Builder::new()
            .spawn(move || {
                if permit.recv().is_err() {
                    return;
                }
                let deadline = Instant::now() + timeout;
                let (tx, rx) = mpsc::channel();
                // Keep waiting for any child even after a dispatch timeout. Neither
                // closing this app nor losing the event receiver should kill it.
                let worker = thread::Builder::new().spawn(move || {
                    let report = |outcome| {
                        let _ = tx.send((now(), outcome));
                    };
                    if let Err(error) = run(target, lookup, gpu, &opener, deadline, &report) {
                        report(Outcome::Failed(error.to_string()));
                    }
                });
                let (at, outcome) =
                    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                        Ok(first) => first,
                        Err(mpsc::RecvTimeoutError::Timeout) => (now(), Outcome::Timeout),
                        Err(mpsc::RecvTimeoutError::Disconnected) => (
                            now(),
                            Outcome::Failed("Launch worker unavailable. Retry".into()),
                        ),
                    };
                let started = matches!(outcome, Outcome::Started);
                send(Event {
                    at,
                    outcome,
                    ..base.clone()
                });
                if started {
                    let (at, outcome) = rx.recv().unwrap_or_else(|_| (now(), Outcome::Timeout));
                    send(Event {
                        at,
                        outcome,
                        ..base
                    });
                }
                drop(worker);
            })
            .context("Cannot start launch worker")?;
        ensure!(register(&request)?, "Game is already starting or running");
        self.active.insert(game.id.clone(), attempt);
        let _ = release.send(());
        Ok(request)
    }

    /// Reject stale, duplicate and out-of-order callbacks before publication.
    pub fn accept(&mut self, event: &Event) -> bool {
        let Some(active) = self.active.get_mut(&event.game) else {
            return false;
        };
        if active.id != event.attempt {
            return false;
        }
        match (&event.outcome, active.running) {
            (Outcome::Started, false) if active.evidence.session_possible() => {
                active.running = true;
                return true;
            }
            (Outcome::Opened, false) if active.evidence != Evidence::Manual => {}
            (Outcome::Failed(_), false) | (Outcome::Finished(_), true) | (Outcome::Timeout, _) => {}
            _ => return false,
        }
        self.active.remove(&event.game);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Evidence {
    Manual,
    NativeEmulator,
    // A command that can stay alive for the lifetime of an external app.
    Launcher,
    Handoff,
}

impl Evidence {
    fn for_target(target: &Target) -> Self {
        match target {
            Target::Manual { .. } => Self::Manual,
            Target::RetroArch {
                core,
                flatpak: false,
                ..
            } if core_name(core)
                .is_some_and(|name| !name.to_ascii_lowercase().contains("launcher")) =>
            {
                Self::NativeEmulator
            }
            Target::RetroArch { .. } | Target::Flatpak(_) => Self::Launcher,
            _ => Self::Handoff,
        }
    }
    fn session_possible(self) -> bool {
        matches!(self, Self::Manual | Self::NativeEmulator)
    }
}

fn confirm_installation(
    target: &Target,
    profile: &Profile,
    key: &str,
    scan: &crate::model::Scan,
) -> Result<()> {
    ensure!(
        scan.error.is_none()
            && scan.profile == *profile
            && profile.enabled
            && scan.entries.iter().any(|entry| entry.available
                && entry.profile == profile.id
                && entry.source == profile.source
                && entry.key == key
                && entry.data.target == *target),
        "The {} installation changed or is unavailable. Rescan before launching",
        profile.source.label()
    );
    if let Target::RetroArch { core, rom, .. } = target {
        ensure!(
            retroarch_files(&profile.root, core, rom),
            "RetroArch requires a trusted installed core and a local content file"
        );
    }
    Ok(())
}

// Each non-URI target has an explicit program and argument vector. No
// imported value supplies flags to a provider or standalone command string.
fn command_for(target: Target, gpu: bool, opener: &Path) -> Result<Command> {
    if matches!(
        target,
        Target::Manual { .. } | Target::RetroArch { .. } | Target::Desktop(_) | Target::Flatpak(_)
    ) {
        ensure!(
            !Path::new("/.flatpak-info").exists(),
            "Host executables require the native Linux build"
        );
    }
    let mut command = match target {
        Target::Manual { exe, args, cwd } => {
            let mut c = Command::new(exe);
            c.args(args);
            if let Some(cwd) = cwd {
                c.current_dir(cwd);
            }
            if gpu {
                c.env("DRI_PRIME", "1");
            }
            c
        }
        Target::RetroArch { core, rom, flatpak } => {
            let mut c = if flatpak {
                let mut c = Command::new("flatpak");
                c.args(["run", RETROARCH_APP]);
                c
            } else {
                Command::new("retroarch")
            };
            c.arg("-L").arg(core).arg(rom);
            c
        }
        Target::Desktop(path) => {
            let mut c = Command::new("gio");
            c.arg("launch").arg(path);
            c
        }
        Target::Flatpak(id) => {
            let mut c = Command::new("flatpak");
            c.arg("run").arg(id);
            c
        }
        _ => {
            let mut c = Command::new(opener);
            c.arg(uri(&target)?);
            c
        }
    };
    if DEFAULTED_STEAM_PAD.load(Ordering::Relaxed) {
        command.env_remove(STEAM_PAD);
    }
    Ok(command)
}

fn run(
    target: Target,
    lookup: Option<(Profile, Id)>,
    gpu: bool,
    opener: &Path,
    deadline: Instant,
    report: &impl Fn(Outcome),
) -> Result<()> {
    validate(&target)?;
    if let Some((profile, key)) = lookup {
        let scan = crate::sources::scan(&profile, &std::sync::atomic::AtomicBool::new(false));
        confirm_installation(&target, &profile, &key, &scan)?;
    } else {
        ensure!(
            !matches!(target, Target::RetroArch { .. } | Target::Itch(_)),
            "A current source profile is required"
        );
    }
    if matches!(target, Target::RetroArch { flatpak: true, .. }) {
        ensure!(
            installed(&Target::Flatpak(RETROARCH_APP.into())),
            "The RetroArch Flatpak is not installed"
        );
    }
    let evidence = Evidence::for_target(&target);
    let command = command_for(target, gpu, opener)?;
    dispatch(command, evidence, deadline, report)
}

fn dispatch(
    mut command: Command,
    evidence: Evidence,
    deadline: Instant,
    report: &impl Fn(Outcome),
) -> Result<()> {
    if Instant::now() >= deadline {
        report(Outcome::Timeout);
        return Ok(());
    }
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context(match evidence {
            Evidence::Manual => {
                "Could not start the executable. Check permissions and working directory"
            }
            Evidence::NativeEmulator => "Cannot start RetroArch. Check the installed emulator",
            _ => "Cannot open source. Check the registered application or runner",
        })?;

    if evidence == Evidence::Handoff {
        return match child.wait() {
            Ok(status) if status.success() => {
                report(Outcome::Opened);
                Ok(())
            }
            Ok(_) => bail!("Source handoff failed. Check the registered application and retry"),
            Err(_) => {
                report(Outcome::Timeout);
                Ok(())
            }
        };
    }

    if evidence != Evidence::Manual {
        // A missing runtime or bad core can fail immediately. A long-running
        // wrapper still proves only dispatch. Reap it without blocking the UI.
        thread::sleep(Duration::from_millis(350));
        match child.try_wait() {
            Ok(Some(status)) => {
                ensure!(
                    status.success(),
                    "Runner exited unsuccessfully. Check the installation and retry"
                );
                report(Outcome::Opened);
                return Ok(());
            }
            Err(_) => {
                report(Outcome::Timeout);
                return Ok(());
            }
            Ok(None) => {}
        }
        if evidence != Evidence::NativeEmulator
            || !fs::read_link(format!("/proc/{}/exe", child.id()))
                .is_ok_and(|p| p.ends_with("retroarch"))
        {
            report(Outcome::Opened);
            let _ = child.wait();
            return Ok(());
        }
    }
    let start = Instant::now();
    report(Outcome::Started);
    match child.wait() {
        Ok(_) => report(Outcome::Finished(start.elapsed().as_secs())),
        Err(_) => report(Outcome::Timeout),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
