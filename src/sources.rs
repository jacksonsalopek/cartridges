//! Read-only discovery. A scan with errors or invalid records cannot prove
//! an installation is missing. Preview and commit are separate operations.
mod databases;
mod heroic;
mod retroarch;
mod steam;

use crate::{
    launch::validate,
    model::{Candidate, Metadata, Profile, Scan, Source},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashSet,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// Conventional locations, existing first. An explicitly selected profile
/// never falls back to a different installation when its root is unavailable.
pub fn roots(source: Source) -> Vec<PathBuf> {
    let home = glib::home_dir();
    let config = glib::user_config_dir();
    let data = glib::user_data_dir();
    let sandbox = home.join(".var/app");
    let mut paths = match source {
        Source::Steam => vec![
            data.join("Steam"),
            home.join(".steam/steam"),
            home.join(".steam/root"),
            sandbox.join("com.valvesoftware.Steam/data/Steam"),
            sandbox.join("com.valvesoftware.Steam/.local/share/Steam"),
            sandbox.join("com.valvesoftware.Steam/.steam/steam"),
        ],
        Source::Heroic => vec![
            config.join("heroic"),
            sandbox.join("com.heroicgameslauncher.hgl/config/heroic"),
        ],
        Source::Lutris => vec![
            data.join("lutris"),
            sandbox.join("net.lutris.Lutris/data/lutris"),
        ],
        Source::Itch => vec![
            config.join("itch"),
            sandbox.join("io.itch.itch/config/itch"),
        ],
        Source::RetroArch => vec![
            config.join("retroarch"),
            sandbox.join("org.libretro.RetroArch/config/retroarch"),
            home.join(".config/retroarch"),
        ],
        _ => return vec![],
    };
    if let Some(host) = env::var_os(
        if matches!(source, Source::Heroic | Source::Itch | Source::RetroArch) {
            "HOST_XDG_CONFIG_HOME"
        } else {
            "HOST_XDG_DATA_HOME"
        },
    ) && let Some(name) = paths[0].file_name()
    {
        paths.push(Path::new(&host).join(name));
    }
    let mut seen = HashSet::new();
    paths
        .retain(|p| p.is_absolute() && seen.insert(p.canonicalize().unwrap_or_else(|_| p.clone())));
    paths.sort_by_key(|p| !p.is_dir());
    paths
}

pub fn scan(profile: &Profile, cancel: &AtomicBool) -> Scan {
    let mut out = Scan {
        profile: profile.clone(),
        ..Default::default()
    };
    if !profile.enabled {
        return out;
    }
    let mut reader = Reader {
        root: &profile.root,
        cancel,
        out: &mut out,
    };
    if let Err(error) = reader.read() {
        out.access_denied = error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        out.error = Some(if out.access_denied {
            "Access denied. Choose Folder to grant access again.".into()
        } else {
            error.to_string()
        });
        out.entries.clear();
    } else {
        // Resolving a collision by iteration order can launch the wrong copy.
        // Quarantine every row with the ambiguous key, independently of title.
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        for entry in &out.entries {
            if !seen.insert(&entry.key) {
                duplicates.insert(entry.key.clone());
            }
        }
        if !duplicates.is_empty() {
            out.entries.retain(|e| !duplicates.contains(&e.key));
            out.invalid.push(format!(
                "{} ambiguous source IDs. Resolve duplicates and retry",
                duplicates.len()
            ));
        }
        out.entries
            .sort_by(|a, b| a.data.title.cmp(&b.data.title).then(a.key.cmp(&b.key)));
    }
    if cancel.load(Ordering::Relaxed) {
        out.error = Some("Scan cancelled".into());
        out.entries.clear();
        out.invalid.clear();
    }
    out
}

struct Reader<'a> {
    root: &'a Path,
    cancel: &'a AtomicBool,
    out: &'a mut Scan,
}

impl Reader<'_> {
    fn read(&mut self) -> Result<()> {
        self.check()?;
        const UNAVAILABLE: &str = "Source folder unavailable. Choose Folder or retry";
        ensure!(self.root.is_absolute(), UNAVAILABLE);
        let metadata = self.root.metadata().context(UNAVAILABLE)?;
        ensure!(
            metadata.is_dir()
                || (self.out.profile.source == Source::RetroArch
                    && self.root.file_name().is_some_and(|n| n == "retroarch.cfg")
                    && metadata.is_file()),
            UNAVAILABLE
        );
        ensure!(!self.out.profile.id.is_empty(), "Missing source profile ID");
        match self.out.profile.source {
            Source::Steam => self.steam(),
            Source::Heroic => self.heroic(),
            Source::Lutris => self.lutris(),
            Source::Itch => self.itch(),
            Source::RetroArch => self.retroarch(),
            _ => bail!("This source does not support scanning"),
        }
    }

    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Scan cancelled");
        ensure!(
            self.out.entries.len() + self.out.invalid.len() < 100_000,
            "Source exceeds the scan limit"
        );
        Ok(())
    }

    fn add(&mut self, key: String, mut data: Metadata, available: bool) {
        data.title = data.title.trim().to_owned();
        if key.is_empty()
            || data.title.is_empty()
            || data.title.len() > 4096
            || data.title.contains('\0')
            || validate(&data.target).is_err()
        {
            self.out
                .invalid
                .push("Invalid title or launch identifier".into());
            return;
        }
        self.out.entries.push(Candidate {
            profile: self.out.profile.id.clone(),
            source: self.out.profile.source,
            key,
            data,
            available,
        });
    }

    /// Local regular files only. Do not block on named pipes, follow escaping
    /// symlinks or allow a growing file to defeat the size limit.
    fn read_text(&self, base: &Path, path: &Path, max: u64) -> Result<String> {
        self.check()?;
        let path = path.canonicalize()?;
        ensure!(
            path.starts_with(base.canonicalize()?) && path.is_file(),
            "Invalid metadata file"
        );
        let file = fs::File::open(path)?;
        ensure!(file.metadata()?.len() <= max, "Metadata too large");
        let mut text = String::new();
        file.take(max + 1).read_to_string(&mut text)?;
        ensure!(text.len() <= max as usize, "Metadata too large");
        self.check()?;
        Ok(text)
    }
}

fn artwork(base: &Path, path: PathBuf) -> Option<PathBuf> {
    let real = path.canonicalize().ok()?;
    (real.starts_with(base.canonicalize().ok()?) && real.is_file()).then_some(real)
}

/// Losing permission is not proof of removal. Keep those records out of
/// the rescan and mark the scan partial so current availability survives.
fn installation(path: &Path) -> Result<bool> {
    ensure!(
        path.is_absolute(),
        "Expected an absolute installation directory"
    );
    match path.metadata() {
        Ok(m) => Ok(m.is_dir()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn child_directory(base: &Path, folder: &str) -> Result<bool> {
    ensure!(
        !folder.is_empty()
            && Path::new(folder)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
        "Invalid installation folder name"
    );
    installation(&base.join(folder))
}

/// Directories containing local installation indexes. A Steam profile can
/// include libraries on separate volumes listed in libraryfolders.vdf.
pub fn index_directories(profile: &Profile, cancel: &AtomicBool) -> Vec<PathBuf> {
    let root = &profile.root;
    if !profile.enabled || root.as_os_str().is_empty() {
        return Vec::new();
    }
    match profile.source {
        Source::Steam => {
            let apps = if root.ends_with("steamapps") {
                root.clone()
            } else {
                root.join("steamapps")
            };
            let mut dirs = Reader {
                root,
                cancel,
                out: &mut Scan::default(),
            }
            .steam_dirs(&apps)
            .unwrap_or_else(|_| vec![apps.clone()]);
            if let Some(steam) = apps.parent() {
                dirs.push(steam.join("appcache"));
                dirs.push(steam.join("appcache/appinfo"));
            }
            dirs
        }
        Source::Heroic => heroic::index_directories(root),
        Source::Lutris => vec![root.clone()],
        Source::Itch if root.ends_with("db") => vec![root.clone()],
        Source::Itch => vec![root.join("db")],
        _ => vec![],
    }
}
