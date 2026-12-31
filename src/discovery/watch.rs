//! Observe installation indexes, never a recursive watch on the user's home.
//! Watch parent directories so atomic replacement of an index is visible.
use super::*;
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use std::{collections::HashMap, mem::MaybeUninit, os::fd::OwnedFd, sync::mpsc};

struct Watches {
    fd: OwnedFd,
    owners: HashMap<i32, Vec<Id>>,
}

impl Watches {
    fn new(profiles: &[Profile], cancel: &AtomicBool) -> Option<Self> {
        let fd = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?;
        let mut owners = HashMap::<_, Vec<_>>::new();
        for profile in profiles {
            for path in sources::index_directories(profile, cancel) {
                let events = WatchFlags::CREATE
                    | WatchFlags::DELETE
                    | WatchFlags::MOVE
                    | WatchFlags::CLOSE_WRITE
                    | WatchFlags::MODIFY
                    | WatchFlags::DELETE_SELF
                    | WatchFlags::MOVE_SELF
                    | WatchFlags::ONLYDIR;
                // An optional store may not have been installed yet.
                let mut dir = path.as_path();
                loop {
                    if let Ok(wd) = inotify::add_watch(&fd, dir, events) {
                        owners.entry(wd).or_default().push(profile.id.clone());
                        break;
                    }
                    if dir == profile.root || !dir.starts_with(&profile.root) {
                        break;
                    }
                    let Some(parent) = dir.parent() else { break };
                    dir = parent;
                }
            }
        }
        Some(Self { fd, owners })
    }

    fn changes(&self) -> HashSet<Id> {
        let mut buf = [MaybeUninit::uninit(); 8192];
        let mut reader = inotify::Reader::new(&self.fd, &mut buf);
        let mut ids = HashSet::new();
        while let Ok(event) = reader.next() {
            let Some(owners) = self.owners.get(&event.wd()) else {
                // An overflow has no watch ID. Recover with a full refresh.
                ids.extend(self.owners.values().flatten().cloned());
                break;
            };
            if event.file_name().is_none_or(|s| {
                let name = s.to_bytes();
                name.starts_with(b"appmanifest_")
                    || name.starts_with(b"pga.db")
                    || name.starts_with(b"butler.db")
                    || name.ends_with(b".json")
                    || name.ends_with(b".vdf")
                    || !name.contains(&b'.')
            }) {
                ids.extend(owners.iter().cloned());
            }
        }
        ids
    }
}

pub(super) fn run(
    profiles: Vec<Profile>,
    first: bool,
    generation: u64,
    cancel: Arc<AtomicBool>,
    requests: mpsc::Receiver<()>,
    sender: Tx,
) {
    let mut profiles = workflow::resolve_roots(profiles, &[]);
    profiles.retain(|p| p.enabled && !p.root.as_os_str().is_empty());
    let mut watches = Watches::new(&profiles, &cancel);
    let mut all = first;
    let mut changed = HashSet::new();
    while !cancel.load(Ordering::Acquire) {
        if all || !changed.is_empty() {
            let scans = profiles
                .iter()
                .filter(|p| all || changed.contains(&p.id))
                .take_while(|_| !cancel.load(Ordering::Acquire))
                .map(|p| sources::scan(p, &cancel))
                .collect::<Vec<_>>();
            if scans.iter().any(|s| s.access_denied) {
                profiles.retain(|p| {
                    !scans
                        .iter()
                        .any(|s| s.access_denied && p.id == s.profile.id)
                });
                watches = Watches::new(&profiles, &cancel);
            }
            if !scans.is_empty()
                && !cancel.load(Ordering::Acquire)
                && sender
                    .send_blocking(Message::Discovered(generation, scans))
                    .is_err()
            {
                return;
            }
            changed.clear();
        }
        // Coalesce bursts from the same installation (WAL writes, renames,
        // temporary files). Activation also refreshes when watches are unavailable.
        match requests.recv_timeout(Duration::from_millis(750)) {
            Ok(()) => all = true,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => all = false,
        }
        if let Some(w) = &watches {
            changed = w.changes();
        }
        if all || !changed.is_empty() {
            watches = Watches::new(&profiles, &cancel);
        }
    }
}
