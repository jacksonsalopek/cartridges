use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Default)]
pub struct Batch {
    pub added: Vec<Id>,
    pub skipped: usize,
}

/// The row set lives on disk for transactional membership and recovery. The
/// capability to reverse that batch belongs only to this running session.
pub(super) struct Undo {
    id: Id,
    preview: Vec<(Id, u64)>,
}

enum Selection<'a> {
    Automatic(bool),
    Review {
        chosen: HashSet<(Id, String)>,
        declined: &'a mut Vec<(Id, String)>,
    },
}

impl Library {
    /// Suppressed entries remain available for explicit selection in Review Games.
    pub fn excluded(&self) -> Result<HashSet<(Id, String)>> {
        if self.number("PRAGMA user_version")? == 1 {
            return Ok(HashSet::new());
        }
        self.db
            .query("SELECT profile,external_key FROM exclusions", &[])?
            .into_iter()
            .map(|row| Ok((field(&row, 0)?.to_owned(), field(&row, 1)?.to_owned())))
            .collect()
    }

    /// Refresh verified metadata even when additions are paused. A background
    /// update cannot consume or replace the user's most recent manual batch.
    pub fn refresh(&self, scans: &[Scan], auto_add: bool) -> Result<Batch> {
        self.write(|| self.reconcile(scans, Selection::Automatic(auto_add && self.auto_add()?)))
    }

    pub fn commit(&self, scans: &[Scan], selected: &[(Id, String)], prior: &View) -> Result<Batch> {
        self.manual_batch(scans, selected, prior, None)
    }

    /// Commit the source settings and the review in the same transaction.
    pub fn commit_review(
        &self,
        scans: &[Scan],
        selected: &[(Id, String)],
        prior: &View,
        auto_add: bool,
    ) -> Result<Batch> {
        self.manual_batch(scans, selected, prior, Some(auto_add))
    }

    fn manual_batch(
        &self,
        scans: &[Scan],
        selected: &[(Id, String)],
        prior: &View,
        auto_add: Option<bool>,
    ) -> Result<Batch> {
        let id = uid();
        let result = self.write(|| {
            let mut declined = Vec::new();
            let batch = self.reconcile(
                scans,
                Selection::Review {
                    chosen: selected.iter().cloned().collect(),
                    declined: &mut declined,
                },
            )?;
            if let Some(enabled) = auto_add {
                self.set_auto_add(enabled)?;
            }
            if !batch.added.is_empty() {
                self.db.query("DELETE FROM batch", &[])?;
                self.db.query(
                    "INSERT INTO batch(singleton,id,prior) VALUES(1,?,?)",
                    &[&id, &encode(prior)?],
                )?;
                for game in &batch.added {
                    self.db.query(
                        "INSERT INTO imported(batch,game,initial_revision) VALUES(?,?,0)",
                        &[&id, game],
                    )?;
                }
            }
            // Only newly excluded keys belong to this batch. Earlier skips
            // must survive Undo, even when the same games appeared in review.
            let owner = if batch.added.is_empty() { "" } else { &id };
            for (profile, key) in declined {
                self.db.query(
                    "INSERT INTO exclusions(profile,external_key,batch) VALUES(?,?,NULLIF(?,''))
                     ON CONFLICT(profile,external_key) DO NOTHING",
                    &[&profile, &key, owner],
                )?;
            }
            Ok(batch)
        })?;
        if !result.added.is_empty() {
            *self.undo.borrow_mut() = Some(Undo {
                id,
                preview: Vec::new(),
            });
        }
        Ok(result)
    }

    fn reconcile(&self, scans: &[Scan], mut selection: Selection<'_>) -> Result<Batch> {
        let stale = self.external_change()?;
        let automatic = matches!(selection, Selection::Automatic(_));
        if stale && automatic {
            // A background result cannot supersede a newer writer's snapshot.
            return Ok(Batch::default());
        }
        let excluded = self.excluded()?;
        let mut profiles = HashSet::new();
        let added = now();
        let mut batch = Batch::default();
        for scan in scans {
            let p = &scan.profile;
            ensure!(profiles.insert(&p.id), "Duplicate source profile");
            ensure!(Source::SCANNABLE.contains(&p.source), "Invalid scan source");
            let complete = !stale && p.enabled && scan.error.is_none() && scan.invalid.is_empty();
            // A moved or disabled folder invalidates an in-flight scan. Only
            // explicit review or Manage Sources can change an existing root.
            if (automatic || stale)
                && let Some(row) = self
                    .db
                    .query(
                        "SELECT source,root,enabled FROM profiles WHERE id=?",
                        &[&p.id],
                    )?
                    .first()
            {
                ensure!(
                    field(row, 0)? == encode(&p.source)?,
                    "Source profile changed. Rescan to continue"
                );
                if field(row, 1)? != encode(&p.root)? || field(row, 2)? != flag(p.enabled) {
                    continue;
                }
            }
            if scan.access_denied {
                // A disconnected volume may return on its own. A permission
                // failure needs another explicit grant in Manage Sources.
                self.save_profile(
                    &Profile {
                        enabled: false,
                        ..p.clone()
                    },
                    false,
                )?;
                continue;
            }
            self.save_profile(p, complete)?;
            if !p.enabled || scan.error.is_some() {
                continue;
            }
            let mut previous = HashMap::new();
            for row in self.db.query(
                "SELECT external_key,id,metadata,available FROM games WHERE profile=?",
                &[&p.id],
            )? {
                previous.insert(
                    field(&row, 0)?.to_owned(),
                    (
                        field(&row, 1)?.to_owned(),
                        decode::<Metadata>(field(&row, 2)?)?,
                        field(&row, 3)? == "1",
                    ),
                );
            }
            let mut seen = HashSet::new();
            for entry in &scan.entries {
                ensure!(
                    entry.profile == p.id
                        && entry.source == p.source
                        && !entry.key.trim().is_empty(),
                    "Invalid source identity"
                );
                ensure!(
                    seen.insert(&entry.key),
                    "Ambiguous source identity. Review this source and retry"
                );
                ensure!(
                    !matches!(entry.data.target, Target::Manual { .. }),
                    "Imported commands require review"
                );
                validate_title(&entry.data.title)?;
                if let Some((game, old, available)) = previous.remove(&entry.key) {
                    if stale
                        || matches!(&selection, Selection::Review { chosen, .. }
                        if chosen.contains(&(p.id.clone(), entry.key.clone())))
                    {
                        // Count a concurrent acquisition as skipped and retain
                        // its newer metadata.
                        continue;
                    }
                    self.refresh_known(&game, &old, available, entry)?;
                    continue;
                }
                if !entry.available {
                    continue;
                }
                let key = (p.id.clone(), entry.key.clone());
                match &mut selection {
                    Selection::Automatic(enabled) => {
                        if !*enabled
                            || !Source::STORES.contains(&p.source)
                            || excluded.contains(&key)
                        {
                            continue;
                        }
                    }
                    Selection::Review { chosen, declined } => {
                        if !chosen.remove(&key) {
                            declined.push(key);
                            continue;
                        }
                        if excluded.contains(&key) {
                            self.db.query(
                                "DELETE FROM exclusions WHERE profile=? AND external_key=?",
                                &[&key.0, &key.1],
                            )?;
                        }
                    }
                }
                let game = Game {
                    id: uid(),
                    entry: entry.clone(),
                    added,
                    ..Default::default()
                };
                self.insert(&game)?;
                batch.added.push(game.id);
            }
            if complete {
                for (game, _, available) in previous.into_values() {
                    if available {
                        self.db
                            .query("UPDATE games SET available=0 WHERE id=?", &[&game])?;
                    }
                }
            }
        }
        if let Selection::Review { chosen, .. } = selection {
            // Only an inserted game consumes a selection. Count all absent,
            // unavailable or concurrently acquired choices exactly once.
            batch.skipped += chosen.len();
        }
        Ok(batch)
    }

    fn refresh_known(
        &self,
        game: &str,
        old: &Metadata,
        available: bool,
        entry: &Candidate,
    ) -> Result<()> {
        let mut data = entry.data.clone();
        data.blacklisted = old.blacklisted;
        data.last_played = data.last_played.max(old.last_played);
        data.seconds = data.seconds.or(old.seconds);
        // Steam manifests establish installation without appinfo.vdf. A
        // cache miss must not erase the last known provider value.
        if entry.source == Source::Steam && data.developer.is_empty() {
            data.developer.clone_from(&old.developer);
        }
        let verified = entry.available && !data.blacklisted;
        if old != &data || verified != available {
            self.db.query(
                "UPDATE games SET metadata=?,available=? WHERE id=?",
                &[&encode(&data)?, flag(verified), game],
            )?;
        }
        Ok(())
    }

    // A background migration can commit through a second connection.
    // Invalidate the local capability before publishing that new snapshot.
    pub(super) fn reconcile_batch(&self) -> Result<()> {
        let mut state = self.undo.borrow_mut();
        if let Some(batch) = state.as_ref()
            && self
                .db
                .query("SELECT 1 FROM batch WHERE id=?", &[&batch.id])?
                .is_empty()
        {
            *state = None;
        }
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        self.undo.borrow().as_ref().is_some_and(|undo| {
            self.desktop_lock.is_some()
                || self
                    .db
                    .query("SELECT 1 FROM batch WHERE id=?", &[&undo.id])
                    .is_ok_and(|rows| !rows.is_empty())
        })
    }

    fn impact(&self, id: &str) -> Result<Vec<(Id, u64)>> {
        let mut changed = Vec::new();
        for row in self.db.query(
            "SELECT g.id,g.revision FROM imported i JOIN games g ON g.id=i.game
            WHERE i.batch=? AND g.revision<>i.initial_revision ORDER BY g.id",
            &[id],
        )? {
            changed.push((field(&row, 0)?.into(), field(&row, 1)?.parse()?));
        }
        Ok(changed)
    }

    /// Ask which entries need confirmation, then pass any to retain to undo.
    /// A concurrent edit invalidates this preview, even if the membership
    /// itself did not change. Return IDs only so clients can redact hidden games.
    pub fn undo_impact(&self) -> Result<Vec<Id>> {
        let mut state = self.undo.borrow_mut();
        let undo = state.as_mut().context("No import to undo")?;
        undo.preview = self.impact(&undo.id)?;
        Ok(undo.preview.iter().map(|(id, _)| id.clone()).collect())
    }

    pub fn undo(&self, keep: &[Id]) -> Result<View> {
        let view = self.write(|| {
            let state = self.undo.borrow();
            let undo = state.as_ref().context("No import to undo")?;
            let rows = self
                .db
                .query("SELECT prior FROM batch WHERE id=?", &[&undo.id])?;
            let prior = decode(field(
                rows.first().context("A newer import replaced this batch")?,
                0,
            )?)?;
            ensure!(
                undo.preview == self.impact(&undo.id)?,
                "Games changed. Review the import again before undoing"
            );
            let mut remove = HashSet::new();
            for row in self
                .db
                .query("SELECT game FROM imported WHERE batch=?", &[&undo.id])?
            {
                remove.insert(field(&row, 0)?.to_owned());
            }
            for game in keep {
                ensure!(remove.remove(game), "Unknown game in import");
            }
            for p in self.playlists()? {
                let remaining: Vec<_> = p
                    .games
                    .iter()
                    .filter(|g| !remove.contains(*g))
                    .cloned()
                    .collect();
                if remaining.len() != p.games.len() {
                    self.replace_order(&p.id, &p.games, &remaining)?;
                }
            }
            // Restore pre-batch choices for declined candidates. Suppress the
            // removed additions themselves until the next explicit selection.
            self.db
                .query("DELETE FROM exclusions WHERE batch=?", &[&undo.id])?;
            for game in remove {
                self.db.query(
                    "INSERT INTO exclusions(profile,external_key)
                     SELECT profile,external_key FROM games WHERE id=?",
                    &[&game],
                )?;
                self.db.query("DELETE FROM games WHERE id=?", &[&game])?;
            }
            self.db.query("DELETE FROM batch WHERE id=?", &[&undo.id])?;
            Ok(prior)
        })?;
        *self.undo.borrow_mut() = None;
        Ok(view)
    }

    pub fn legacy_mappings(&self, dataset: &str) -> Result<HashMap<String, Id>> {
        self.db
            .query(
                "SELECT original,game FROM legacy WHERE dataset=?",
                &[dataset],
            )?
            .into_iter()
            .map(|row| Ok((field(&row, 0)?.to_owned(), field(&row, 1)?.to_owned())))
            .collect()
    }

    pub fn mapped(&self, dataset: &str, key: &str) -> Result<Option<Id>> {
        let rows = self.db.query(
            "SELECT game FROM legacy WHERE dataset=? AND original=?",
            &[dataset, key],
        )?;
        rows.first()
            .map(|r| field(r, 0).map(str::to_owned))
            .transpose()
    }

    /// The migration worker first verifies a staged copy, then calls this
    /// against the same base revision. Never replace a changed destination.
    pub fn import_legacy(
        &self,
        dataset: &str,
        games: Vec<(String, Game)>,
        expected_revision: u64,
    ) -> Result<Vec<Id>> {
        self.import_legacy_cancellable(dataset, games, expected_revision, &AtomicBool::new(false))
    }

    pub fn import_legacy_cancellable(
        &self,
        dataset: &str,
        games: Vec<(String, Game)>,
        expected_revision: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<Id>> {
        self.write_cancellable(cancel, || {
            ensure!(!dataset.is_empty(), "Missing legacy dataset");
            ensure!(
                self.revision()? == expected_revision,
                "Library changed. Preview migration again"
            );
            let mut added = Vec::new();
            let mut keys = HashSet::new();
            for (key, g) in games {
                ensure!(!cancel.load(Ordering::Acquire), "Migration cancelled");
                ensure!(
                    !key.is_empty() && keys.insert(key.clone()),
                    "Ambiguous legacy identity"
                );
                if self.mapped(dataset, &key)?.is_some() {
                    continue;
                }
                let entry = &g.entry;
                ensure!(
                    !matches!(entry.data.target, Target::Manual { .. })
                        && g.prefs.target.as_ref().is_none_or(|target| matches!(
                            target,
                            Target::Review(_)
                        ) && *target
                            == entry.data.target),
                    "Legacy commands require review"
                );
                let source = self
                    .db
                    .query("SELECT source FROM profiles WHERE id=?", &[&entry.profile])?;
                if let Some(row) = source.first() {
                    ensure!(
                        field(row, 0)? == encode(&entry.source)?,
                        "Legacy source conflict"
                    );
                } else {
                    self.save_profile(
                        &Profile {
                            id: entry.profile.clone(),
                            source: entry.source,
                            ..Default::default()
                        },
                        false,
                    )?;
                }
                self.insert(&g)?;
                self.db.query(
                    "INSERT INTO legacy(dataset,original,game) VALUES(?,?,?)",
                    &[dataset, &key, &g.id],
                )?;
                added.push(g.id);
            }
            if !added.is_empty() {
                self.db.query("DELETE FROM batch", &[])?;
            }
            Ok(added)
        })
        .inspect(|added| {
            if !added.is_empty() {
                *self.undo.borrow_mut() = None;
            }
        })
    }
}
