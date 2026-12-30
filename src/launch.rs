//! Typed provider handoffs and observed local processes. No command strings
//! cross this boundary. Only an observed process exit can finish a session.
use crate::model::{Event, Game, Id, Outcome, Profile, Source, Target, now, uid};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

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

/// Used by Edit Game and checked again immediately before dispatch.
pub fn validate(target: &Target) -> Result<()> {
    if let Target::Manual { exe, args, cwd } = target {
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
    local: bool,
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
        let cave = if matches!(target, Target::Itch(_)) {
            let profile = profile
                .filter(|p| p.source == Source::Itch && p.id == game.entry.profile && p.enabled)
                .context("Locate the itch.io profile and rescan before launching")?;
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
            local: matches!(target, Target::Manual { .. }),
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
                    if let Err(error) = run(target, cave, gpu, &opener, deadline, &report) {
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
            (Outcome::Started, false) if active.local => {
                active.running = true;
                return true;
            }
            (Outcome::Opened, false) if !active.local => {}
            (Outcome::Failed(_), false) | (Outcome::Finished(_), true) | (Outcome::Timeout, _) => {}
            _ => return false,
        }
        self.active.remove(&event.game);
        true
    }
}

fn run(
    target: Target,
    cave: Option<(Profile, Id)>,
    gpu: bool,
    opener: &Path,
    deadline: Instant,
    report: &impl Fn(Outcome),
) -> Result<()> {
    validate(&target)?;
    if let Some((profile, key)) = cave {
        let check = crate::sources::scan(&profile, &std::sync::atomic::AtomicBool::new(false));
        ensure!(
            check.error.is_none()
                && check
                    .entries
                    .iter()
                    .any(|e| e.available && e.key == key && e.data.target == target),
            "The itch.io installation changed or is unavailable. Rescan before launching"
        );
    }
    let local = matches!(target, Target::Manual { .. });
    let mut command = if let Target::Manual { exe, args, cwd } = target {
        ensure!(
            !Path::new("/.flatpak-info").exists(),
            "Host executables require the native Linux build"
        );
        let mut command = Command::new(exe);
        command.args(args);
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        if gpu {
            command.env("DRI_PRIME", "1");
        }
        command
    } else {
        let mut command = Command::new(opener);
        command.arg(uri(&target)?);
        command
    };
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
        .context(if local {
            "Could not start the executable. Check permissions and working directory"
        } else {
            "Cannot open source. Check xdg-open and the registered application"
        })?;
    let start = Instant::now();
    if local {
        report(Outcome::Started);
    }
    match child.wait() {
        Ok(_) if local => report(Outcome::Finished(start.elapsed().as_secs())),
        Ok(status) if status.success() => report(Outcome::Opened),
        Ok(_) => bail!("Source handoff failed. Check the registered application and retry"),
        Err(_) => report(Outcome::Timeout),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
