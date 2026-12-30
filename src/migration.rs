//! Read-only preview followed by staged verification and a single live transaction.
//! All functions do blocking I/O and are intended for the library worker.
mod record;
mod stage;

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    artwork::{self, digest, read_regular},
    library::Library,
    model::{Game, Source, Target},
};
use anyhow::{Context, Result, ensure};

pub use stage::activate_into;

#[derive(Clone)]
pub struct Preview {
    pub version: &'static str,
    pub ready: usize,
    pub known: usize,
    pub conflicts: usize,
    pub unsupported: usize,
    pub malformed: usize,
    /// Included in ready. Launch always requires a new, reviewed target.
    pub review: usize,
    pub issues: Vec<String>,
    /// GTK tombstones are exclusions for first-run source discovery.
    pub removed: HashSet<(Source, String)>,
    root: PathBuf,
    dataset: String,
    records: Vec<Pending>,
    total: usize,
}

#[derive(Clone)]
struct Pending {
    key: String,
    game: Game,
    fingerprint: String,
    cover: Option<(String, String)>,
}

#[derive(Debug)]
pub struct Report {
    pub imported: usize,
    pub skipped: usize,
    pub conflicts: usize,
    pub backup: Option<PathBuf>,
}

// Load both identity indexes at one revision. A different legacy filename can
// still point to a previously migrated record, e.g. a changed Lutris runner.
#[derive(Default)]
struct Existing {
    known: HashSet<String>,
    identities: HashSet<(String, String)>,
}

impl Existing {
    fn load(db: &Library, dataset: &str) -> Result<Self> {
        let snapshot = db.snapshot()?;
        let known = db.legacy_mappings(dataset)?.into_keys().collect();
        ensure!(
            snapshot.revision == db.revision()?,
            "Library changed. Preview migration again"
        );
        let identities = snapshot
            .games
            .into_iter()
            .map(|game| (game.entry.profile, game.entry.key))
            .collect();
        Ok(Self { known, identities })
    }
}

fn check(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Acquire), "Migration cancelled");
    Ok(())
}

// Linux directory handles pin each approved parent while inspecting its
// children. No path component supplied by a record is used to find a file.
struct Dir(File);

impl Dir {
    fn open(path: &Path) -> std::io::Result<Self> {
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
            .map(Self)
    }

    fn path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()))
    }
}

const MAX_JSON: u64 = 64 * 1024;
const MAX_DATA: u64 = 128 * 1024 * 1024;
const MAX_RECORDS: usize = 100_000;

/// Only the two standard GTK data roots. Never inspect arbitrary folders
/// under the user's home directory to find records.
pub fn locations() -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    [
        glib::user_data_dir().join("cartridges"),
        glib::home_dir().join(".var/app/page.kramo.Cartridges/data/cartridges"),
    ]
    .into_iter()
    .filter(|path| path.join("games").is_dir())
    .filter_map(|path| path.canonicalize().ok())
    .filter(|path| seen.insert(path.clone()))
    .collect()
}

pub fn preview(legacy_dir: &Path) -> Result<Preview> {
    preview_cancellable(legacy_dir, &AtomicBool::new(false))
}

pub fn preview_cancellable(legacy_dir: &Path, cancel: &AtomicBool) -> Result<Preview> {
    inspect(legacy_dir, None, cancel)
}

/// Compare the preview with an existing library without writing to either one.
pub fn preview_for_library(
    legacy_dir: &Path,
    db: &Library,
    cancel: &AtomicBool,
) -> Result<Preview> {
    inspect(legacy_dir, Some(db), cancel)
}

fn inspect(legacy_dir: &Path, db: Option<&Library>, cancel: &AtomicBool) -> Result<Preview> {
    check(cancel)?;
    let root = legacy_dir
        .canonicalize()
        .context("Choose a readable Cartridges folder")?;
    let dir = Dir::open(&root)?;
    let games =
        Dir::open(&dir.path().join("games")).context("Choose the folder containing games/")?;
    let covers = Dir::open(&dir.path().join("covers"));
    let dataset = digest(root.as_os_str().as_encoded_bytes());
    let existing = db
        .map(|db| Existing::load(db, &dataset))
        .transpose()?
        .unwrap_or_default();
    let mut preview = Preview {
        root,
        dataset,
        version: "1.5",
        ready: 0,
        known: 0,
        total: 0,
        conflicts: 0,
        unsupported: 0,
        malformed: 0,
        review: 0,
        issues: Vec::new(),
        removed: HashSet::new(),
        records: Vec::new(),
    };
    if let Err(e) = &covers
        && e.kind() != std::io::ErrorKind::NotFound
    {
        preview
            .issues
            .push("Cannot read the covers folder safely. Skipping artwork.".into());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(games.path())? {
        check(cancel)?;
        ensure!(files.len() < MAX_RECORDS, "Too many files in games/");
        files.push(entry?.file_name());
    }
    files.sort();
    preview.total = files.len();
    let mut total_json_bytes = 0;
    let mut recognized = false;
    let mut identities = HashMap::new();
    let mut pending = Vec::new();
    for filename in files {
        check(cancel)?;
        let path = Path::new(&filename);
        let name = path.to_string_lossy();
        let bytes = read_regular(&games.path().join(path), MAX_JSON);
        if let Ok(bytes) = &bytes {
            total_json_bytes += bytes.len() as u64;
            ensure!(total_json_bytes <= MAX_DATA, "Too much metadata in games/");
        }
        let record = bytes
            .as_ref()
            .ok()
            .filter(|_| path.extension().is_some_and(|ext| ext == "json"))
            .and_then(|bytes| serde_json::from_slice::<record::Record>(bytes).ok());
        let Some(record) = record else {
            // A new schema may change the required fields too. Never stage a
            // partial mixed-version library just because deserialization failed.
            if let Ok(bytes) = &bytes
                && let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes)
                && let Some(version) = value.get("version")
            {
                ensure!(
                    version.as_f64() == Some(1.5),
                    "Unsupported record version in {name}. Expected v1.5"
                );
            }
            preview.malformed += 1;
            preview
                .issues
                .push(format!("{name} — unreadable or malformed"));
            continue;
        };
        ensure!(
            record.version == 1.5,
            "Unsupported record version in {name}. Expected v1.5"
        );
        recognized = true;
        let key = record.game_id.clone();
        if key.trim().is_empty()
            || key.chars().any(char::is_control)
            || path.file_stem().and_then(|s| s.to_str()) != Some(&key)
        {
            preview.conflicts += 1;
            preview
                .issues
                .push(format!("{name} — ID does not match filename"));
            continue;
        }
        if record.removed {
            if let Ok(game) = record.game(&preview.dataset) {
                preview.removed.insert((game.entry.source, game.entry.key));
            }
            preview.unsupported += 1;
            preview
                .issues
                .push(format!("{name} — previously removed, left in original"));
            continue;
        }
        let Ok(game) = record.game(&preview.dataset) else {
            preview.malformed += 1;
            preview
                .issues
                .push(format!("{name} — invalid title, source or date"));
            continue;
        };
        if existing.known.contains(&key) {
            preview.known += 1;
            continue;
        }
        let identity = (game.entry.profile.clone(), game.entry.key.clone());
        if existing.identities.contains(&identity) {
            preview.conflicts += 1;
            preview.issues.push(format!(
                "{key} — this source ID is already assigned to another record"
            ));
            continue;
        }
        *identities.entry(identity).or_insert(0) += 1;
        let cover = covers
            .as_ref()
            .ok()
            .and_then(|covers| preview.cover(covers, &key));
        pending.push(Pending {
            key,
            game,
            fingerprint: digest(&bytes?),
            cover,
        });
    }
    ensure!(
        recognized,
        "No recognizable v1.5 records in games/ ({} malformed)",
        preview.malformed
    );
    let mut reconnect_emulators = 0;
    for item in pending {
        check(cancel)?;
        let game = &item.game;
        let key = &item.key;
        if identities[&(game.entry.profile.clone(), game.entry.key.clone())] > 1 {
            preview.conflicts += 1;
            preview
                .issues
                .push(format!("{key} — duplicate source ID, left in original"));
            continue;
        }
        if matches!(game.target(), Target::RetroArch { .. }) {
            preview.ready += 1;
            reconnect_emulators += 1;
        } else if matches!(game.target(), Target::Itch(_)) {
            preview.ready += 1;
            preview.issues.push(format!(
                "{key} — enable the itch.io profile and rescan before playing"
            ));
        } else if game.entry.source == Source::Legacy
            || (!game.entry.available && !matches!(game.target(), Target::Review(_)))
        {
            preview.unsupported += 1;
            preview.issues.push(format!(
                "{key} — copied disabled, choose an executable in Edit Game"
            ));
        } else {
            preview.ready += 1;
            if matches!(game.target(), Target::Review(_)) {
                preview.review += 1;
                preview.issues.push(format!(
                    "{key} — review command in Edit Game before playing"
                ));
            }
        }
        preview.records.push(item);
    }
    if reconnect_emulators > 0 {
        preview.issues.push(format!(
            "{reconnect_emulators} RetroArch games need a playlist scan before playing"
        ));
    }
    Ok(preview)
}

impl Preview {
    pub fn covers(&self) -> usize {
        self.records
            .iter()
            .filter(|item| item.cover.is_some())
            .count()
    }
    fn cover(&mut self, covers: &Dir, key: &str) -> Option<(String, String)> {
        for ext in ["gif", "tiff"] {
            let filename = format!("{key}.{ext}");
            let path = covers.path().join(&filename);
            if let Err(error) = path.symlink_metadata()
                && error.kind() == std::io::ErrorKind::NotFound
            {
                continue;
            }
            if let Ok(bytes) = read_regular(&path, artwork::MAX_BYTES)
                && artwork::decode(&bytes).is_ok()
            {
                return Some((filename, digest(&bytes)));
            }
            self.issues.push(format!(
                "{filename} — invalid, inaccessible or oversized artwork"
            ));
        }
        None
    }
}
