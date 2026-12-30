use super::*;
use std::cmp::Reverse;

/// Use the same compatibility normalization and full Unicode case folding
/// for playlist uniqueness, sorting and search, including composed accents.
pub(super) fn fold(text: &str) -> String {
    use glib::{NormalizeMode::AllCompose, casefold, normalize};
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let text = normalize(text, AllCompose);
    normalize(casefold(text), AllCompose).into()
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub games: Vec<Game>,
    pub playlists: Vec<Playlist>,
    pub profiles: Vec<Profile>,
    pub revision: u64,
    // Index once per committed revision, not once per keystroke or tile.
    indexes: HashMap<Id, usize>,
    search: Vec<(String, String)>,
    platforms: std::collections::BTreeMap<String, usize>,
}

impl Snapshot {
    pub fn game(&self, id: &str) -> Option<&Game> {
        self.indexes.get(id).and_then(|&i| self.games.get(i))
    }

    pub fn playlist(&self, id: &str) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn platforms(&self) -> &std::collections::BTreeMap<String, usize> {
        &self.platforms
    }

    fn eligible(&self, scope: &Scope) -> Box<dyn Iterator<Item = usize> + '_> {
        if let Scope::Playlist(id) = scope {
            return Box::new(
                self.playlist(id)
                    .into_iter()
                    .flat_map(|p| &p.games)
                    .filter_map(|id| self.indexes.get(id).copied())
                    .filter(|&i| !self.games[i].prefs.hidden),
            );
        }
        let scope = scope.clone();
        Box::new(self.games.iter().enumerate().filter_map(move |(i, game)| {
            let eligible = match scope {
                Scope::Hidden => game.prefs.hidden,
                Scope::Favorites => !game.prefs.hidden && game.prefs.favorite,
                Scope::Source(source) => !game.prefs.hidden && game.source() == source,
                Scope::Platform(ref name) => {
                    !game.prefs.hidden
                        && game.source() == Source::RetroArch
                        && game.entry.data.platform.as_ref() == Some(name)
                }
                Scope::All => !game.prefs.hidden,
                Scope::Playlist(_) => unreachable!(),
            };
            eligible.then_some(i)
        }))
    }

    pub fn count(&self, scope: &Scope) -> usize {
        if let Scope::Platform(name) = scope {
            return self.platforms.get(name).copied().unwrap_or_default();
        }
        self.eligible(scope).count()
    }

    pub fn visible(&self, view: &View) -> Vec<Id> {
        let query = fold(view.query.trim());
        let mut indexes: Vec<_> = self
            .eligible(&view.scope)
            .filter(|&i| {
                let (title, developer) = &self.search[i];
                query.is_empty() || title.contains(&query) || developer.contains(&query)
            })
            .collect();
        if !matches!(view.scope, Scope::Playlist(_)) {
            indexes.sort_unstable_by_key(|&i| {
                let game = &self.games[i];
                let date = match view.sort {
                    Sort::Added => Some(game.added),
                    Sort::Played => game.last_played,
                    Sort::Title => None,
                };
                (Reverse(date), &self.search[i].0, &game.id)
            });
        }
        indexes
            .into_iter()
            .map(|i| self.games[i].id.clone())
            .collect()
    }
}

const GAMES: &str = "SELECT g.id,g.profile,g.external_key,g.metadata,g.available,
    g.added,g.revision,g.local_last,g.local_seconds,p.overrides
    FROM games g JOIN preferences p ON p.game=g.id";
const PROFILES: &str = "SELECT id,source,root,enabled,scanned FROM profiles";

fn profile_from_row(row: &[Option<String>]) -> Result<Profile> {
    Ok(Profile {
        id: field(row, 0)?.into(),
        source: decode(field(row, 1)?)?,
        root: decode(field(row, 2)?)?,
        enabled: field(row, 3)? == "1",
        scanned: row[4].as_ref().map(|v| v.parse()).transpose()?,
    })
}

fn game_from_row(row: &[Option<String>], source: Source) -> Result<Game> {
    let data: Metadata = decode(field(row, 3)?)?;
    let last_played = row[7].as_ref().map(|s| s.parse()).transpose()?;
    let seconds = row[8].as_ref().map(|s| s.parse()).transpose()?;
    Ok(Game {
        id: field(row, 0)?.into(),
        // An authoritative total may include local sessions.
        // Keep the two sources independent and never sum them.
        seconds: data.seconds.or(seconds),
        last_played: data.last_played.max(last_played),
        entry: Candidate {
            profile: field(row, 1)?.into(),
            key: field(row, 2)?.into(),
            source,
            available: field(row, 4)? == "1",
            data,
        },
        prefs: decode(field(row, 9)?)?,
        added: field(row, 5)?.parse()?,
        revision: field(row, 6)?.parse()?,
    })
}

impl Library {
    /// Resolve the requested identity and its current profile together.
    /// This stays on the primary-key indexes, independent of grid size.
    pub fn launch_info(&self, id: &str) -> Result<(Game, Profile)> {
        self.transaction(false, || {
            let games = self.db.query(&format!("{GAMES} WHERE g.id=?"), &[id])?;
            let row = games.first().context("Game no longer exists")?;
            let profiles = self
                .db
                .query(&format!("{PROFILES} WHERE id=?"), &[field(row, 1)?])?;
            let profile = profile_from_row(profiles.first().context("Missing game source")?)?;
            Ok((game_from_row(row, profile.source)?, profile))
        })
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        self.transaction(false, || {
            let mut snap = Snapshot {
                revision: self.revision()?,
                playlists: self.playlists()?,
                ..Default::default()
            };
            let mut sources = HashMap::new();
            for row in self.db.query(&format!("{PROFILES} ORDER BY rowid"), &[])? {
                let p = profile_from_row(&row)?;
                sources.insert(p.id.clone(), p.source);
                snap.profiles.push(p);
            }
            for row in self.db.query(&format!("{GAMES} ORDER BY g.rowid"), &[])? {
                let source = *sources
                    .get(field(&row, 1)?)
                    .context("Missing game source")?;
                let game = game_from_row(&row, source)?;
                if source == Source::RetroArch
                    && !game.prefs.hidden
                    && let Some(platform) = &game.entry.data.platform
                {
                    *snap.platforms.entry(platform.clone()).or_default() += 1;
                }
                snap.indexes.insert(game.id.clone(), snap.games.len());
                snap.search
                    .push((fold(game.title()), fold(game.developer())));
                snap.games.push(game);
            }
            if self.external_change()? {
                self.reconcile_batch()?;
            }
            self.observed.set(self.number("PRAGMA data_version")?);
            Ok(snap)
        })
    }
}
