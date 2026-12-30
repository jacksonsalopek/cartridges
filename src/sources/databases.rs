use super::{Reader, artwork, child_directory, installation};
use crate::{
    launch::{decimal, safe_id},
    model::{Metadata, Target},
    sqlite::Db,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

/// These adapters read only known columns. Older schema variants can omit
/// optional metadata. An absent required column fails the whole source.
struct Columns(HashSet<String>);
impl Columns {
    fn read(db: &Db, table: &str) -> Result<Self> {
        let rows = db.query("SELECT name FROM pragma_table_info(?)", &[table])?;
        Ok(Self(
            rows.into_iter()
                .filter_map(|mut r| r.pop().flatten())
                .collect(),
        ))
    }
    fn optional(&self, name: &'static str) -> &'static str {
        if self.0.contains(name) { name } else { "NULL" }
    }
    fn cave(&self, name: &'static str) -> String {
        if self.0.contains(name) {
            format!("c.{name}")
        } else {
            "NULL".into()
        }
    }
}

fn open(root: &Path, name: &str) -> Result<Db> {
    let path = root
        .join(name)
        .canonicalize()
        .context("Database unavailable. Choose Folder or retry")?;
    ensure!(
        path.starts_with(root.canonicalize()?),
        "Database is outside the chosen source folder"
    );
    Db::read_only(&path).context("Cannot read the source database. Check permissions and retry")
}

impl Reader<'_> {
    pub(super) fn lutris(&mut self) -> Result<()> {
        let db = open(self.root, "pga.db")?;
        let columns = Columns::read(&db, "games")?;
        let query = format!(
            "SELECT id,name,{},{},{},{} FROM games WHERE installed = 1",
            columns.optional("slug"),
            columns.optional("lastplayed"),
            columns.optional("playtime"),
            columns.optional("year")
        );
        let rows = db
            .query_cancellable(&query, &[], self.cancel)
            .context("Cannot read Lutris games. Check the database format")?;
        for row in rows {
            self.check()?;
            let value = |i: usize| row[i].as_deref();
            let id = value(0).unwrap_or_default();
            let cover = value(2).filter(|s| safe_id(s)).and_then(|slug| {
                let dir = self.root.join("coverart");
                artwork(&dir, dir.join(format!("{slug}.jpg")))
            });
            let last_played = value(3).and_then(|s| s.parse().ok()).filter(|&n| n > 0);
            // Lutris stores fractional hours.
            let seconds = value(4)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|hours| (0.0..i64::MAX as f64 / 3600.0).contains(hours))
                .map(|h| (h * 3600.).round() as u64);
            self.add(
                id.into(),
                Metadata {
                    title: value(1).unwrap_or_default().into(),
                    cover,
                    last_played,
                    seconds,
                    year: value(5)
                        .and_then(|s| s.parse().ok())
                        .filter(|&year| year > 0),
                    target: Target::Lutris(id.into()),
                    ..Default::default()
                },
                true,
            );
        }
        Ok(())
    }

    pub(super) fn itch(&mut self) -> Result<()> {
        let db = open(
            self.root,
            if self.root.ends_with("db") {
                "butler.db"
            } else {
                "db/butler.db"
            },
        )?;
        let caves = Columns::read(&db, "caves")?;
        let locations = Columns::read(&db, "install_locations")?;
        let (location, join) =
            if caves.0.contains("install_location_id") && locations.0.contains("path") {
                (
                    "l.path",
                    "LEFT JOIN install_locations l ON c.install_location_id=l.id",
                )
            } else {
                ("NULL", "")
            };
        let query = format!(
            "SELECT c.id,c.game_id,g.title,{},{},{},{},{},{location} FROM caves c
            LEFT JOIN games g ON c.game_id=g.id {join}",
            caves.cave("upload_id"),
            caves.cave("seconds_run"),
            caves.cave("morphing"),
            caves.cave("custom_install_folder"),
            caves.cave("install_folder_name")
        );
        let rows = db
            .query_cancellable(&query, &[], self.cancel)
            .context("Cannot read itch.io installations. Check the database format")?;
        // The external protocol selects a game and optional upload, not a
        // cave. Never guess between indistinguishable local installations.
        let mut by_game = HashMap::new();
        let mut by_upload = HashMap::new();
        for row in &rows {
            self.check()?;
            let game = row[1].as_deref();
            *by_game.entry(game).or_insert(0) += 1;
            *by_upload.entry((game, row[3].as_deref())).or_insert(0) += 1;
        }
        for row in &rows {
            self.check()?;
            let value = |i: usize| row[i].as_deref();
            let game = value(1);
            let cave = value(0).unwrap_or_default();
            let id = game.unwrap_or_default();
            let upload = value(3).filter(|s| !matches!(*s, "" | "0"));
            if !safe_id(cave) || !decimal(id) || upload.is_some_and(|s| !decimal(s)) {
                self.out
                    .invalid
                    .push("Invalid itch.io installation ID".into());
                continue;
            }
            if (upload.is_none() && by_game[&game] > 1) || by_upload[&(game, value(3))] > 1 {
                self.out
                    .invalid
                    .push("Several itch.io installations match this launch target".into());
                continue;
            }
            let target = Target::Itch(upload.map_or_else(|| id.into(), |u| format!("{id}:{u}")));
            let path_result = match (value(6).filter(|s| !s.is_empty()), value(7), value(8)) {
                (Some(custom), _, _) => installation(Path::new(custom)),
                (_, Some(folder), Some(location)) => child_directory(Path::new(location), folder),
                (_, Some(_), None) => Ok(false),
                _ => Ok(true),
            };
            let Ok(installed) = path_result else {
                self.out
                    .invalid
                    .push("Cannot access an itch.io installation folder".into());
                continue;
            };
            let available = installed && !matches!(value(5), Some("1" | "true"));
            self.add(
                cave.into(),
                Metadata {
                    title: value(2).unwrap_or_default().into(),
                    seconds: value(4).and_then(|s| s.parse().ok()),
                    target,
                    ..Default::default()
                },
                available,
            );
        }
        Ok(())
    }
}
