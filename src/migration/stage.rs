use super::*;
use crate::model::uid;
use std::os::unix::fs::DirBuilderExt;

// A stage owns only new paths. Rollback cannot remove the old library, an
// original cover, or any file that existed before this attempt.
struct Stage {
    folder: PathBuf,
    published: Vec<PathBuf>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        for path in &self.published {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Stage {
    fn new(destination: &Path) -> Result<Self> {
        let folder = destination.join(format!(".migration-{}", uid()));
        fs::DirBuilder::new().mode(0o700).create(&folder)?;
        Ok(Self {
            folder,
            published: Vec::new(),
        })
    }

    fn publish(&mut self, from: &Path, to: &Path) -> Result<()> {
        // Link on the same filesystem, with exclusive creation. Until the live
        // transaction commits, references to these paths exist only in staging.
        fs::hard_link(from, to)?;
        self.published.push(to.to_owned());
        Ok(())
    }
}

/// Stage on the same filesystem as the destination. A fresh backup and a
/// successful dry run on an independent database precede the only live write.
/// A stale live revision rejects the entire transaction.
pub fn activate_into(
    preview: &Preview,
    db: &mut Library,
    data_dir: &Path,
    cancelled: &AtomicBool,
) -> Result<Report> {
    check(cancelled)?;
    let destination = data_dir
        .canonicalize()
        .context("Open the destination library first")?;
    ensure!(
        !destination.starts_with(&preview.root) && !preview.root.starts_with(&destination),
        "The original and destination library folders must be separate"
    );
    let revision = db.revision()?;
    let existing = Existing::load(db, &preview.dataset)?;
    let mut conflicts = preview.conflicts;
    let mut pending = Vec::new();
    for item in &preview.records {
        check(cancelled)?;
        if existing.known.contains(&item.key) {
            continue;
        }
        let entry = &item.game.entry;
        if existing
            .identities
            .contains(&(entry.profile.clone(), entry.key.clone()))
        {
            conflicts += 1;
            continue;
        }
        pending.push(item);
    }
    let skipped = preview.total - pending.len();
    if pending.is_empty() {
        return Ok(Report {
            imported: 0,
            conflicts,
            skipped,
            backup: None,
        });
    }

    let mut stage = Stage::new(&destination)?;
    let source = Dir::open(&preview.root)?;
    let games = Dir::open(&source.path().join("games"))?;
    let mut records = Vec::with_capacity(pending.len());
    let mut artwork = Vec::new();
    let covers = destination.join("covers");
    for item in pending {
        check(cancelled)?;
        let file = games.path().join(format!("{}.json", item.key));
        let bytes = read_regular(&file, MAX_JSON)?;
        ensure!(
            digest(&bytes) == item.fingerprint,
            "Game changed. Preview migration again"
        );
        let mut game = item.game.clone();
        if let Some((file, fingerprint)) = &item.cover {
            let originals = Dir::open(&source.path().join("covers"))?;
            let bytes = read_regular(&originals.path().join(file), artwork::MAX_BYTES)?;
            ensure!(
                digest(&bytes) == *fingerprint,
                "Cover changed. Preview migration again"
            );
            let path = artwork::store_cover(artwork::decode(&bytes)?, &stage.folder)?;
            let final_path = covers.join(path.file_name().context("Invalid staged artwork")?);
            game.prefs.cover = Some(final_path.clone());
            artwork.push((path, final_path));
        }
        records.push((item.key.clone(), game));
    }

    check(cancelled)?;
    let backup = stage.folder.join("backup.sqlite3");
    db.backup(&backup)?;
    File::open(&backup)?.sync_all()?;
    let staged = stage.folder.join("staged.sqlite3");
    fs::copy(&backup, &staged)?;
    let trial = Library::open(&staged)?;
    trial.verify()?;
    let count = trial.snapshot()?.games.len();
    check(cancelled)?;
    let ids =
        trial.import_legacy_cancellable(&preview.dataset, records.clone(), revision, cancelled)?;
    trial.verify()?;
    let snapshot = trial.snapshot()?;
    ensure!(
        ids.len() == records.len() && snapshot.games.len() == count + ids.len(),
        "Staged game count mismatch"
    );
    let mapped = trial.legacy_mappings(&preview.dataset)?;
    for (key, game) in &records {
        check(cancelled)?;
        ensure!(
            mapped.get(key) == Some(&game.id) && snapshot.game(&game.id) == Some(game),
            "Staged record verification failed"
        );
    }
    drop(trial);

    if !artwork.is_empty() {
        artwork::private_dir(&covers)?;
        for (path, final_path) in artwork {
            check(cancelled)?;
            stage.publish(&path, &final_path)?;
            artwork::decode(&read_regular(&final_path, artwork::MAX_BYTES)?)?;
        }
        File::open(&covers)?.sync_all()?;
    }
    let backups = destination.join("backups");
    artwork::private_dir(&backups)?;
    let saved = backups.join(format!("before-migration-{}.sqlite3", uid()));
    stage.publish(&backup, &saved)?;
    File::open(backups)?.sync_all()?;
    File::open(&destination)?.sync_all()?;
    check(cancelled)?;
    // Keep the existing connection and session state. The replay uses the exact
    // same IDs, paths and base revision as the verified dry run.
    let added = db.import_legacy_cancellable(&preview.dataset, records, revision, cancelled)?;
    stage.published.clear();
    Ok(Report {
        imported: added.len(),
        conflicts,
        skipped,
        backup: Some(saved),
    })
}
