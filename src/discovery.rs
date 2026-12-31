//! Source settings and manual review share one scan draft. A worker only
//! reads local metadata. All decisions and writes stay on the library owner.
use super::*;
use std::{collections::HashSet, sync::mpsc};

mod watch;

#[derive(Default)]
pub struct Discovery {
    generation: u64,
    cancel: Arc<AtomicBool>,
    requests: Option<mpsc::SyncSender<()>>,
    unverified: HashSet<Id>,
    pub denied: HashSet<Id>,
}

impl Discovery {
    pub fn request(&self) {
        if let Some(tx) = &self.requests {
            let _ = tx.try_send(());
        }
    }

    pub fn current(&self, generation: u64) -> bool {
        generation == self.generation && self.requests.is_some()
    }

    fn pause(&mut self) {
        self.generation += 1;
        self.cancel.store(true, Ordering::Release);
        self.requests = None;
    }

    // A partial read is evidence only for the records it returned. Preserve
    // cached metadata and memberships for the rest, but require verification
    // before dispatching a provider launch.
    pub fn observe(&mut self, snap: &Snapshot, scans: &[Scan]) {
        for scan in scans {
            let p = &scan.profile;
            if scan.access_denied {
                self.denied.insert(p.id.clone());
            } else if p.enabled {
                self.denied.remove(&p.id);
            }
            let partial = scan.error.is_some() || !scan.invalid.is_empty();
            let verified: HashSet<_> = scan.entries.iter().map(|c| &c.key).collect();
            for game in snap.games.iter().filter(|g| g.entry.profile == p.id) {
                if p.enabled && partial && !verified.contains(&game.entry.key) {
                    self.unverified.insert(game.id.clone());
                } else {
                    self.unverified.remove(&game.id);
                }
            }
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.pause();
    }
}

fn profiles(saved: &[Profile], review: bool, fixture: bool) -> Vec<Profile> {
    let mut result = Vec::new();
    for source in Source::SCANNABLE {
        let store = Source::STORES.contains(&source);
        if !store && fixture {
            continue;
        }
        let mut existing = saved.iter().filter(|p| p.source == source).peekable();
        if existing.peek().is_none() {
            if store || review {
                result.push(Profile {
                    source,
                    id: uid(),
                    enabled: true,
                    ..Default::default()
                });
            }
        } else {
            for p in existing {
                let mut p = p.clone();
                if review && p.root.as_os_str().is_empty() && p.id.starts_with("legacy-") {
                    p.enabled = true;
                }
                result.push(p);
            }
        }
    }
    result
}

impl Launcher {
    pub fn watch_sources(&mut self, first: bool) {
        if self.fixture.is_some()
            || self.manage.is_some()
            || self.import.is_some()
            || self.discovery.requests.is_some()
        {
            return;
        }
        let profiles = profiles(&self.snap.profiles, false, false)
            .into_iter()
            .filter(|p| p.enabled && Source::STORES.contains(&p.source))
            .collect();
        let (tx, rx) = mpsc::sync_channel(1);
        self.discovery.requests = Some(tx);
        self.discovery.cancel = Default::default();
        let cancel = self.discovery.cancel.clone();
        let generation = self.discovery.generation;
        let sender = self.sender.clone();
        std::thread::spawn(move || watch::run(profiles, first, generation, cancel, rx, sender));
    }

    pub fn needs_reconnect(&self, g: &Game) -> bool {
        Source::SCANNABLE.contains(&g.source())
            && g.prefs.target.is_none()
            && (!g.entry.available
                || self.discovery.unverified.contains(&g.id)
                || self
                    .snap
                    .profiles
                    .iter()
                    .any(|p| p.id == g.entry.profile && !p.enabled))
    }

    pub fn apply_discovery(&mut self, scans: &[Scan], auto: bool, cx: &mut App) -> Result<()> {
        self.db.refresh(scans, auto)?;
        self.discovery.observe(&self.snap, scans);
        if self.db.revision()? != self.snap.revision {
            let anchor = self.anchor;
            self.reload()?;
            // Preserve the user's scroll position even when sorting by recent additions.
            self.anchor = anchor;
            self.refresh_editor(cx);
        }
        Ok(())
    }

    pub fn open_sources(&mut self, manage: bool, w: &mut Window, cx: &mut App) -> Result<()> {
        if self.import.is_some() {
            self.close(w);
            return Ok(());
        }
        if !manage && let Some(draft) = self.manage.take() {
            // Review freezes exactly what the settings dialog just read.
            self.import = Some(draft);
            self.close(w);
            w.focus(&self.focus);
            self.cursor = 0;
            self.picker_scroll = UniformListScrollHandle::new();
            return Ok(());
        }
        let draft = Import {
            profiles: profiles(&self.snap.profiles, !manage, self.fixture.is_some()),
            auto_add: self.db.auto_add()?,
            excluded: self.db.excluded()?,
            ..Default::default()
        };
        self.discovery.pause();
        self.close(w);
        self.picker_scroll = UniformListScrollHandle::new();
        self.cursor = 0;
        if manage {
            self.manage = Some(draft);
            self.show(Panel::ManageSources, w, cx);
        } else {
            self.import = Some(draft);
            w.focus(&self.focus);
        }
        self.start_scan(None);
        Ok(())
    }

    pub fn save_sources(&mut self, w: &mut Window, cx: &mut App) -> Result<()> {
        let draft = self.manage.as_mut().context("Open Manage Sources")?;
        ensure!(!draft.loading, "Wait for the scan to finish");
        let auto = draft.auto_add;
        self.db.save_sources(&draft.profiles, auto)?;
        let scans = std::mem::take(&mut draft.scans);
        self.close(w);
        self.apply_discovery(&scans, auto, cx)
    }

    pub fn source_draft(&mut self) -> Option<&mut Import> {
        self.manage.as_mut().or(self.import.as_mut())
    }

    pub fn start_scan(&mut self, only: Option<Id>) {
        self.stop_scan();
        let Some(draft) = self.source_draft() else {
            return;
        };
        draft.loading = true;
        draft.reconnected = None;
        let profiles = draft.profiles.clone();
        // Reuse unaffected results. If another request was interrupted,
        // also finish any missing or changed profile before enabling Done.
        let cached: Vec<_> = draft
            .scans
            .iter()
            .filter(|s| only.as_ref().is_some_and(|id| *id != s.profile.id))
            .map(|s| s.profile.clone())
            .collect();
        let retry = only
            .as_ref()
            .and_then(|id| profiles.iter().find(|p| p.id == *id))
            .filter(|_| {
                draft
                    .profiles
                    .iter()
                    .eq(draft.scans.iter().map(|s| &s.profile))
            })
            .map(|p| p.source);
        let saved = self.snap.profiles.clone();
        let fixture = self.fixture.clone();
        let (seq, tx, guard) = (self.scan_seq, self.sender.clone(), self.scan_guard.clone());
        std::thread::spawn(move || {
            let profiles = if retry.is_some() {
                profiles
            } else {
                workflow::resolve_roots(profiles, &saved)
            };
            let mut seen = HashSet::new();
            let mut scans = Vec::new();
            for p in &profiles {
                if guard.load(Ordering::Acquire) {
                    return;
                }
                // Check aliases of the same provider while leaving other
                // providers completely untouched during a targeted retry.
                if retry.is_some_and(|source| source != p.source) {
                    continue;
                }
                let duplicate = p.enabled
                    && p.root
                        .canonicalize()
                        .is_ok_and(|path| !seen.insert((p.source, path)));
                let scan = if !p.enabled {
                    Scan {
                        profile: p.clone(),
                        ..Default::default()
                    }
                } else if p.root.as_os_str().is_empty() || duplicate {
                    Scan {
                        profile: p.clone(),
                        error: Some(
                            if duplicate {
                                "This source folder is already listed."
                            } else {
                                "Multiple installations found. Choose a folder."
                            }
                            .into(),
                        ),
                        ..Default::default()
                    }
                } else if cached.contains(p) {
                    continue;
                } else if let Some(root) = &fixture {
                    fixture::scans(root, std::slice::from_ref(p)).remove(0)
                } else {
                    sources::scan(p, &guard)
                };
                scans.push(scan);
            }
            if !guard.load(Ordering::Acquire) {
                let _ = tx.send_blocking(Message::Scan(seq, profiles, scans));
            }
        });
    }

    pub fn finish_scan(&mut self, profiles: Vec<Profile>, scans: Vec<Scan>, w: &mut Window) {
        let managing = self.manage.is_some();
        let Some(draft) = self.manage.as_mut().or(self.import.as_mut()) else {
            return;
        };
        for scan in &scans {
            if scan.profile.enabled
                && scan.error.is_none()
                && scan.invalid.is_empty()
                && draft.scans.iter().any(|s| {
                    s.profile.id == scan.profile.id && (s.error.is_some() || !s.invalid.is_empty())
                })
            {
                let available: HashSet<_> = scan
                    .entries
                    .iter()
                    .filter(|c| c.available)
                    .map(|c| &c.key)
                    .collect();
                let kept = self
                    .snap
                    .games
                    .iter()
                    .filter(|g| g.entry.profile == scan.profile.id && !g.prefs.hidden);
                let total = kept.clone().count();
                let n = kept.filter(|g| available.contains(&g.entry.key)).count();
                let confirmation = match n {
                    0 => String::new(),
                    1 => " 1 game is available again.".to_owned(),
                    2 if total == 2 => " Both games are available again.".to_owned(),
                    _ => format!(" {n} games are available again."),
                };
                draft.reconnected = Some(format!(
                    "{} reconnected.{confirmation}",
                    scan.profile.source.label()
                ));
            }
        }
        // New results supersede only the corresponding old profiles. Moving
        // the retained scans avoids copying every candidate during Retry.
        let mut by_id: std::collections::HashMap<_, _> = draft
            .scans
            .drain(..)
            .chain(scans)
            .map(|s| (s.profile.id.clone(), s))
            .collect();
        draft.profiles = profiles;
        let scans = draft
            .profiles
            .iter()
            .filter_map(|p| by_id.remove(&p.id))
            .collect();
        draft.ready(scans, &self.snap);
        if self.fixture.is_some() {
            draft.choices.sort_by(|a, b| a.0.key.cmp(&b.0.key));
        }
        if managing {
            if let Some(note) = draft.reconnected.clone() {
                self.speak(note, w);
            }
        } else {
            self.cursor = 0;
            self.picker_scroll = UniformListScrollHandle::new();
            let count = draft.count();
            self.speak(format!("{count} games selected for import"), w);
        }
    }
}
