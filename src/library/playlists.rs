use super::*;

impl Library {
    pub(super) fn playlists(&self) -> Result<Vec<Playlist>> {
        let mut lists: Vec<Playlist> = Vec::new();
        for row in self.db.query(
            "SELECT p.id,p.name,p.revision,e.game FROM playlists p
             LEFT JOIN entries e ON e.playlist=p.id ORDER BY p.rowid,e.position",
            &[],
        )? {
            let id = field(&row, 0)?;
            if lists.last().is_none_or(|p| p.id != id) {
                lists.push(Playlist {
                    id: id.into(),
                    name: field(&row, 1)?.into(),
                    revision: field(&row, 2)?.parse()?,
                    games: Vec::new(),
                });
            }
            if let Some(game) = &row[3] {
                lists.last_mut().unwrap().games.push(game.clone());
            }
        }
        Ok(lists)
    }

    fn current_playlist(&self, id: &str, revision: u64) -> Result<Playlist> {
        let p = self
            .playlists()?
            .into_iter()
            .find(|p| p.id == id)
            .context("Playlist was deleted")?;
        ensure!(
            p.revision == revision,
            "Playlist changed. Reload the current order and try again"
        );
        Ok(p)
    }

    fn check_name(&self, name: &str, id: &str) -> Result<String> {
        ensure!(
            !name.is_empty() && !name.contains('\0'),
            "Enter a playlist name"
        );
        let norm = snapshot::fold(name);
        ensure!(
            self.db
                .query(
                    "SELECT 1 FROM playlists WHERE normalized=? AND id<>?",
                    &[&norm, id]
                )?
                .is_empty(),
            "A playlist with this name already exists"
        );
        Ok(norm)
    }

    pub fn create_playlist(&self, name: &str, games: &[Id]) -> Result<Id> {
        self.write(|| {
            let id = uid();
            let name = name.trim();
            let norm = self.check_name(name, &id)?;
            self.db.query(
                "INSERT INTO playlists(id,name,normalized,revision) VALUES(?,?,?,0)",
                &[&id, name, &norm],
            )?;
            self.replace_order(&id, &[], games)?;
            Ok(id)
        })
    }

    /// The supplied list represents the full desired order, including any
    /// hidden members. Use reorder() for moves against visible positions.
    pub fn set_playlist(&self, id: &str, revision: u64, name: &str, games: &[Id]) -> Result<()> {
        self.write(|| {
            let current = self.current_playlist(id, revision)?;
            let name = name.trim();
            let norm = self.check_name(name, id)?;
            self.db.query(
                "UPDATE playlists SET name=?,normalized=? WHERE id=?",
                &[name, &norm, id],
            )?;
            self.replace_order(id, &current.games, games)
        })
    }

    pub fn delete_playlist(&self, id: &str) -> Result<()> {
        self.write(|| {
            self.db.query("DELETE FROM playlists WHERE id=?", &[id])?;
            ensure!(
                self.number("SELECT changes()")? == 1,
                "Playlist was deleted"
            );
            Ok(())
        })
    }

    pub fn set_memberships(&self, game: &str, playlists: &[Id]) -> Result<()> {
        self.write(|| {
            ensure!(
                !self.external_change()?,
                "Playlist memberships changed. Review the current library and retry"
            );
            ensure!(
                !self
                    .db
                    .query("SELECT 1 FROM games WHERE id=?", &[game])?
                    .is_empty(),
                "Game no longer exists"
            );
            let mut desired: HashSet<_> = playlists.iter().collect();
            for p in self.playlists()? {
                let keep = desired.remove(&p.id);
                if keep == p.games.iter().any(|g| g == game) {
                    continue;
                }
                let mut ids = p.games.clone();
                if keep {
                    ids.push(game.to_owned());
                } else {
                    ids.retain(|g| g != game);
                }
                self.replace_order(&p.id, &p.games, &ids)?;
            }
            ensure!(desired.is_empty(), "A selected playlist was deleted");
            Ok(())
        })
    }

    /// to is a zero-based rank among all non-hidden members, without a query.
    /// Preserve the original slots of every hidden game, even across a move.
    pub fn reorder(&self, id: &str, revision: u64, game: &str, to: usize) -> Result<()> {
        self.write(|| {
            let p = self.current_playlist(id, revision)?;
            let mut slots = Vec::new();
            for row in self.db.query(
                "SELECT e.position,p.overrides FROM entries e
                JOIN preferences p ON p.game=e.game WHERE e.playlist=? ORDER BY e.position",
                &[id],
            )? {
                if !decode::<Prefs>(field(&row, 1)?)?.hidden {
                    let slot: usize = field(&row, 0)?.parse()?;
                    ensure!(slot < p.games.len(), "Invalid playlist position");
                    slots.push(slot);
                }
            }
            let mut visible: Vec<_> = slots.iter().map(|&i| p.games[i].clone()).collect();
            let from = visible
                .iter()
                .position(|g| g == game)
                .context("Game is no longer visible in this playlist")?;
            ensure!(to < visible.len(), "Invalid playlist position");
            if from == to {
                return Ok(());
            }
            let moved = visible.remove(from);
            visible.insert(to, moved);
            let mut order = p.games.clone();
            for (slot, id) in slots.into_iter().zip(visible) {
                order[slot] = id;
            }
            self.replace_order(id, &p.games, &order)
        })
    }

    pub(super) fn replace_order(&self, id: &str, before: &[Id], after: &[Id]) -> Result<()> {
        let old: HashSet<_> = before.iter().collect();
        let new: HashSet<_> = after.iter().collect();
        ensure!(
            new.len() == after.len(),
            "A game can appear only once in this playlist"
        );
        for game in old.symmetric_difference(&new) {
            self.touch(game)?;
        }
        self.db
            .query("DELETE FROM entries WHERE playlist=?", &[id])?;
        for (position, game) in after.iter().enumerate() {
            self.db.query(
                "INSERT INTO entries(playlist,game,position) VALUES(?,?,?)",
                &[id, game, &position.to_string()],
            )?;
        }
        self.db
            .query("UPDATE playlists SET revision=revision+1 WHERE id=?", &[id])?;
        Ok(())
    }
}
