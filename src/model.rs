//! Types shared by the durable library, discovery and window controller.
//! All wall times are UTC Unix seconds. None means unknown.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type Id = String;
pub fn uid() -> Id {
    uuid::Uuid::new_v4().to_string()
}
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Steam,
    Heroic,
    Lutris,
    Itch,
    #[default]
    Manual,
    Legacy,
}
impl Source {
    pub const SCANNABLE: [Self; 4] = [Self::Steam, Self::Heroic, Self::Lutris, Self::Itch];
    pub fn label(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Heroic => "Heroic",
            Self::Lutris => "Lutris",
            Self::Itch => "itch.io",
            Self::Manual => "Manual",
            Self::Legacy => "Legacy",
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub id: Id,
    pub source: Source,
    pub root: PathBuf,
    pub enabled: bool,
    pub scanned: Option<i64>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Target {
    Steam(String),
    Heroic {
        store: String,
        id: String,
    },
    Lutris(String),
    Itch(String),
    Manual {
        exe: PathBuf,
        args: Vec<String>,
        cwd: Option<PathBuf>,
    },
    Review(String),
    #[default]
    Unsupported,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Metadata {
    pub title: String,
    pub developer: String,
    pub year: Option<i32>,
    pub description: String,
    pub cover: Option<PathBuf>,
    pub target: Target,
    pub last_played: Option<i64>,
    pub seconds: Option<u64>,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Candidate {
    pub profile: Id,
    pub key: String,
    pub source: Source,
    pub data: Metadata,
    pub available: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Prefs {
    pub favorite: bool,
    pub hidden: bool,
    pub gpu: bool,
    pub title: Option<String>,
    pub developer: Option<String>,
    pub target: Option<Target>,
    pub cover: Option<PathBuf>,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Game {
    pub id: Id,
    pub entry: Candidate,
    pub prefs: Prefs,
    pub added: i64,
    pub revision: u64,
    pub last_played: Option<i64>,
    pub seconds: Option<u64>,
}
impl Game {
    pub fn title(&self) -> &str {
        self.prefs
            .title
            .as_deref()
            .unwrap_or(&self.entry.data.title)
    }
    pub fn developer(&self) -> &str {
        self.prefs
            .developer
            .as_deref()
            .unwrap_or(&self.entry.data.developer)
    }
    pub fn target(&self) -> &Target {
        self.prefs
            .target
            .as_ref()
            .unwrap_or(&self.entry.data.target)
    }
    pub fn cover(&self) -> Option<&PathBuf> {
        self.prefs.cover.as_ref().or(self.entry.data.cover.as_ref())
    }
    pub fn source(&self) -> Source {
        self.entry.source
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Playlist {
    pub id: Id,
    pub name: String,
    pub revision: u64,
    pub games: Vec<Id>,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Favorites,
    Hidden,
    Playlist(Id),
    Source(Source),
}
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Played,
    Added,
    Title,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct View {
    pub scope: Scope,
    pub sort: Sort,
    pub query: String,
    pub selected: Option<Id>,
    pub list: bool,
    pub collapsed: bool,
}

#[derive(Debug, Default, Clone)]
pub struct Scan {
    pub profile: Profile,
    pub entries: Vec<Candidate>,
    pub invalid: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Requested,
    Opened,
    Started,
    Finished(u64),
    Failed(String),
    Timeout,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub game: Id,
    pub attempt: Id,
    pub at: i64,
    pub outcome: Outcome,
}
