//! Serialized writes and immutable query snapshots for the local library.
//! Source metadata remains separate from user preferences and local evidence.
//! The on-disk revision advances once per successful modifying transaction.
use crate::{model::*, sqlite::Db};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{from_str as decode, to_string as encode};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

mod history;
mod import;
mod playlists;
mod snapshot;
pub use import::Batch;
pub use snapshot::Snapshot;

pub struct Library {
    db: Db,
    session: Id,
    desktop_lock: Option<std::fs::File>,
    launched: Cell<bool>,
    observed: Cell<u64>,
    undo: RefCell<Option<import::Undo>>,
}

fn field(row: &[Option<String>], index: usize) -> Result<&str> {
    row.get(index)
        .and_then(Option::as_deref)
        .context("Missing library field")
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

struct Transaction<'a>(&'a Db);
impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        let _ = self.0.query("ROLLBACK", &[]);
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // A launcher closing is not evidence of a game's exit. Allow later
        // retries, but preserve any confirmed start and never infer duration.
        if self.launched.get() {
            let _ = self.write(|| {
                self.db.query(
                    "UPDATE attempts SET result='unknown'
                WHERE owner=? AND result IN ('requested','running')",
                    &[&self.session],
                )
            });
        }
    }
}

impl Library {
    /// One interactive service owns dispatch for this database. A second GUI
    /// must not spawn a process before finding out its request was rejected.
    /// The kernel releases this advisory lock on exit, including after a crash.
    pub fn open_desktop(path: &Path) -> Result<Self> {
        Self::ensure_file(path)?;
        let lock = std::fs::File::open(path)?;
        lock.try_lock()
            .context("This library is already open in another instance")?;
        // Claim ownership before upgrading a database another build may be using.
        let mut lib = Self::from_db(Db::open(path)?, Some(path))?;
        lib.desktop_lock = Some(lock);
        lib.write(|| {
            lib.db.query(
                "UPDATE attempts SET result='unknown'
            WHERE result IN ('requested','running')",
                &[],
            )
        })?;
        Ok(lib)
    }

    /// Open a database file, never silently adopting an unfamiliar schema.
    pub fn open(path: &Path) -> Result<Self> {
        Self::ensure_file(path)?;
        Self::from_db(Db::open(path)?, Some(path))
    }

    fn ensure_file(path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // A library can contain private launch arguments. Create new database
        // files with owner-only permissions, including under a shared umask.
        if path != Path::new(":memory:") {
            use std::os::unix::fs::OpenOptionsExt;
            if let Err(e) = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)
                && e.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.into());
            }
        }
        Ok(())
    }

    /// Inspect an existing library without creating files or taking ownership
    /// of the running desktop's launch attempts.
    pub fn inspect(path: &Path) -> Result<Self> {
        Self::from_db(Db::read_only(path)?, None)
    }

    fn from_db(db: Db, writable: Option<&Path>) -> Result<Self> {
        let lib = Self {
            db,
            session: uid(),
            desktop_lock: None,
            launched: Cell::new(false),
            observed: Cell::new(0),
            undo: RefCell::new(None),
        };
        let version = lib.number("PRAGMA user_version")?;
        if let Some(path) = writable
            && version < 2
        {
            if version == 1 {
                lib.revision()?;
                let backups = path.with_file_name("backups");
                crate::artwork::private_dir(&backups)?;
                let backup = backups.join(format!("before-discovery-{}.sqlite3", uid()));
                lib.backup(&backup)
                    .context("Cannot back up the library before upgrading")?;
                Self::inspect(&backup)?.verify()?;
            }
            lib.transaction(true, || {
                // Recheck after acquiring the writer lock in case a second
                // connection completed the upgrade while we were waiting.
                let version = lib.number("PRAGMA user_version")?;
                if version == 0 {
                    ensure!(
                        lib.number(
                            "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'"
                        )? == 0,
                        "Unrecognized database. Choose a new library or restore a backup"
                    );
                    lib.apply_schema(include_str!("library/schema.sql"))?;
                }
                if version < 2 {
                    lib.revision()?;
                    lib.apply_schema(include_str!("library/discovery.sql"))?;
                }
                Ok(())
            })?;
        }
        ensure!(
            matches!(lib.number("PRAGMA user_version")?, 1 | 2),
            "Unsupported library version. Open it with a compatible version of Cartridges"
        );
        lib.revision()?;
        lib.observed.set(lib.number("PRAGMA data_version")?);
        Ok(lib)
    }

    fn apply_schema(&self, script: &str) -> Result<()> {
        for sql in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            self.db.query(sql, &[])?;
        }
        Ok(())
    }

    // Unlike the public revision, data_version only changes when a different
    // connection commits. A desktop service has exclusive app ownership.
    fn external_change(&self) -> Result<bool> {
        Ok(self.observed.get() != self.number("PRAGMA data_version")?)
    }

    fn transaction<T>(&self, write: bool, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.db
            .query(if write { "BEGIN IMMEDIATE" } else { "BEGIN" }, &[])?;
        let guard = Transaction(&self.db);
        let value = f()?;
        self.db.query("COMMIT", &[])?;
        std::mem::forget(guard);
        Ok(value)
    }

    fn number(&self, sql: &str) -> Result<u64> {
        let rows = self.db.query(sql, &[])?;
        Ok(field(rows.first().context("Missing database value")?, 0)?.parse()?)
    }

    fn write<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.write_cancellable(&AtomicBool::new(false), f)
    }

    fn write_cancellable<T>(
        &self,
        cancel: &AtomicBool,
        f: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.transaction(true, || {
            let before = self.number("SELECT total_changes()")?;
            let value = f()?;
            if self.number("SELECT total_changes()")? != before {
                self.db
                    .query("UPDATE state SET revision = revision + 1", &[])?;
            }
            ensure!(!cancel.load(Ordering::Acquire), "Migration cancelled");
            Ok(value)
        })
    }

    pub fn revision(&self) -> Result<u64> {
        self.number("SELECT revision FROM state")
    }

    /// Make a consistent, independent copy before activating a migration.
    /// SQLite includes committed WAL data. Never overwrite a previous backup.
    pub fn backup(&self, path: &Path) -> Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let name = path.to_str().context("Invalid backup path")?;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        if let Err(e) = self.db.query("VACUUM INTO ?", &[name]) {
            let _ = std::fs::remove_file(path);
            return Err(e);
        }
        Ok(())
    }

    pub fn verify(&self) -> Result<()> {
        self.transaction(false, || {
            let checks = self.db.query("PRAGMA integrity_check", &[])?;
            ensure!(
                checks.len() == 1 && field(&checks[0], 0)? == "ok",
                "Library integrity check failed"
            );
            ensure!(
                self.db.query("PRAGMA foreign_key_check", &[])?.is_empty(),
                "Broken library references"
            );
            let missing = self.number(
                "SELECT count(*) FROM games WHERE id NOT IN (SELECT game FROM preferences)",
            )?;
            ensure!(missing == 0, "Missing preferences");
            let gaps = self.db.query(
                "SELECT playlist FROM entries GROUP BY playlist
                                    HAVING max(position)+1<>count(*)",
                &[],
            )?;
            ensure!(gaps.is_empty(), "Non-contiguous playlist positions");
            Ok(())
        })
    }

    pub fn set_profile(&self, profile: &Profile) -> Result<()> {
        self.write(|| self.save_profile(profile, false))
    }

    pub fn auto_add(&self) -> Result<bool> {
        // Inspecting a v1 backup must not upgrade it.
        Ok(self.number("PRAGMA user_version")? == 1
            || self.number("SELECT auto_add FROM state")? != 0)
    }

    fn set_auto_add(&self, enabled: bool) -> Result<()> {
        self.db.query(
            "UPDATE state SET auto_add=?1 WHERE auto_add<>?1",
            &[flag(enabled)],
        )?;
        Ok(())
    }

    /// Apply a Manage Sources draft without importing or removing any games.
    pub fn save_sources(&self, profiles: &[Profile], auto_add: bool) -> Result<()> {
        self.write(|| {
            let mut ids = HashSet::new();
            for p in profiles {
                ensure!(ids.insert(&p.id), "Duplicate source profile");
                ensure!(Source::SCANNABLE.contains(&p.source), "Invalid scan source");
                self.save_profile(p, false)?;
            }
            self.set_auto_add(auto_add)
        })
    }

    fn save_profile(&self, profile: &Profile, successful: bool) -> Result<()> {
        ensure!(!profile.id.is_empty(), "Missing source profile");
        let source = encode(&profile.source)?;
        let existing = self
            .db
            .query("SELECT source FROM profiles WHERE id=?", &[&profile.id])?;
        if let Some(row) = existing.first() {
            ensure!(field(row, 0)? == source, "A profile cannot change source");
        }
        let scanned = if successful {
            Some(now())
        } else {
            profile.scanned
        };
        self.db.query(
            "INSERT INTO profiles(id,source,root,enabled,scanned) VALUES(?,?,?,?,NULLIF(?,''))
            ON CONFLICT(id) DO UPDATE SET root=excluded.root,enabled=excluded.enabled,
            scanned=CASE WHEN ?6 THEN excluded.scanned
                         WHEN profiles.root<>excluded.root THEN NULL
                         ELSE profiles.scanned END
            WHERE profiles.root<>excluded.root OR profiles.enabled<>excluded.enabled
               OR (?6 AND profiles.scanned IS NULL)",
            &[
                &profile.id,
                &source,
                &encode(&profile.root)?,
                flag(profile.enabled),
                &scanned.map(|dt| dt.to_string()).unwrap_or_default(),
                flag(successful),
            ],
        )?;
        Ok(())
    }

    fn check_prefs(prefs: &Prefs, previous: Option<&Target>) -> Result<()> {
        if let Some(title) = &prefs.title {
            validate_title(title)?;
        }
        if let Some(target) = &prefs.target
            && Some(target) != previous
        {
            validate_manual(target)?;
        }
        Ok(())
    }

    fn insert(&self, game: &Game) -> Result<()> {
        let item = &game.entry;
        validate_title(&item.data.title)?;
        let review = matches!(item.data.target, Target::Review(_)).then_some(&item.data.target);
        Self::check_prefs(&game.prefs, review)?;
        ensure!(
            !game.id.is_empty() && !item.key.trim().is_empty(),
            "Missing game identity"
        );
        let seconds = game.seconds.map(i64::try_from).transpose()?;
        self.db.query(
            "INSERT INTO games(id,profile,external_key,metadata,available,
               added,revision,local_last,local_seconds)
             VALUES(?,?,?,?,?,?,?,NULLIF(?,''),NULLIF(?,''))",
            &[
                &game.id,
                &item.profile,
                &item.key,
                &encode(&item.data)?,
                flag(item.available),
                &game.added.to_string(),
                &game.revision.to_string(),
                &game.last_played.map(|t| t.to_string()).unwrap_or_default(),
                &seconds.map(|s| s.to_string()).unwrap_or_default(),
            ],
        )?;
        self.db.query(
            "INSERT INTO preferences(game,overrides) VALUES(?,?)",
            &[&game.id, &encode(&game.prefs)?],
        )?;
        Ok(())
    }

    pub fn add(&self, mut data: Metadata, prefs: Prefs) -> Result<Id> {
        self.write(|| {
            validate_manual(&data.target)?;
            data.title = data.title.trim().to_owned();
            let profile = Profile {
                id: "manual".into(),
                source: Source::Manual,
                enabled: true,
                ..Default::default()
            };
            self.save_profile(&profile, false)?;
            let game = Game {
                id: uid(),
                added: now(),
                prefs,
                last_played: data.last_played.take(),
                seconds: Some(data.seconds.take().unwrap_or_default()),
                entry: Candidate {
                    profile: profile.id,
                    key: uid(),
                    source: Source::Manual,
                    data,
                    available: true,
                },
                ..Default::default()
            };
            self.insert(&game)?;
            Ok(game.id)
        })
    }

    /// Replace only user-owned fields. Resetting an override exposes the
    /// latest source value, even after a rescan or lost installation.
    pub fn edit(&self, id: &str, mut prefs: Prefs) -> Result<()> {
        self.write(|| {
            if let Some(title) = prefs.title.as_mut() {
                *title = title.trim().to_owned();
            }
            let rows = self
                .db
                .query("SELECT overrides FROM preferences WHERE game=?", &[id])?;
            let old: Prefs = decode(field(rows.first().context("Game no longer exists")?, 0)?)?;
            Self::check_prefs(&prefs, old.target.as_ref())?;
            if old.hidden != prefs.hidden {
                // A visible destination refers to a different slot after a hide.
                self.db.query(
                    "UPDATE playlists SET revision=revision+1
                    WHERE id IN (SELECT playlist FROM entries WHERE game=?)",
                    &[id],
                )?;
            }
            self.touch(id)?;
            self.db.query(
                "UPDATE preferences SET overrides=? WHERE game=?",
                &[&encode(&prefs)?, id],
            )?;
            Ok(())
        })
    }

    // Game revision tracks user changes, including membership and play, not
    // source metadata refreshes. This keeps Undo meaningful after a rescan.
    fn touch(&self, id: &str) -> Result<()> {
        self.db
            .query("UPDATE games SET revision=revision+1 WHERE id=?", &[id])?;
        ensure!(
            self.number("SELECT changes()")? == 1,
            "This game no longer exists"
        );
        Ok(())
    }
}

fn validate_title(title: &str) -> Result<()> {
    ensure!(
        !title.trim().is_empty() && !title.contains('\0'),
        "Enter a game title"
    );
    Ok(())
}

fn validate_manual(target: &Target) -> Result<()> {
    let Target::Manual { exe, args, cwd } = target else {
        bail!("Choose a manual executable")
    };
    use std::os::unix::fs::PermissionsExt;
    ensure!(
        exe.is_absolute()
            && exe
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0),
        "Choose an executable file with run permission"
    );
    ensure!(
        cwd.as_ref().is_none_or(|p| p.is_absolute() && p.is_dir()),
        "Choose a valid working directory"
    );
    ensure!(
        args.iter().all(|arg| !arg.contains('\0')),
        "Invalid argument"
    );
    Ok(())
}
