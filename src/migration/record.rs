//! JSON schema emitted by the released v2.12.1 writer. The *record* version
//! is independent of the version of the application that created it.
use anyhow::{Result, ensure};
use serde::Deserialize;

use crate::{
    launch::{safe_id, validate},
    model::{Candidate, Game, Metadata, Prefs, Source, Target, uid},
};

#[derive(Deserialize)]
pub(super) struct Record {
    pub version: f64,
    pub game_id: String,
    pub removed: bool,
    source: String,
    name: String,
    developer: Option<String>,
    executable: Command,
    added: i64,
    last_played: i64,
    #[serde(deserialize_with = "visibility")]
    hidden: bool,
    blacklisted: bool,
    // Accepted extension fields. Stock v2.12.1 does not write these.
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    dedicated_gpu: bool,
}

// The Lutris category lookup in v2.12.1 can serialize a SQLite int or NULL.
fn visibility<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::Bool(value) => Ok(value),
        serde_json::Value::Null => Ok(false),
        serde_json::Value::Number(n) if n.as_u64() == Some(0) => Ok(false),
        serde_json::Value::Number(n) if n.as_u64() == Some(1) => Ok(true),
        _ => Err(serde::de::Error::custom("Invalid visibility flag")),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Command {
    Line(String),
    Arguments(Vec<String>),
}

impl Record {
    pub(super) fn game(self, dataset: &str) -> Result<Game> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.len() <= 4096
                && !self.name.contains('\0')
                && self
                    .developer
                    .as_ref()
                    .is_none_or(|s| s.len() <= 4096 && !s.contains('\0'))
                && !self.source.trim().is_empty()
                && !self.source.contains('\0')
                && self.source.len() <= 256,
            "Invalid title or source"
        );
        ensure!(
            (0..=253_402_300_799).contains(&self.added)
                && (0..=253_402_300_799).contains(&self.last_played),
            "Invalid date"
        );
        let command = match self.executable {
            Command::Line(line) => line,
            Command::Arguments(args) => shell_words::join(args),
        };
        ensure!(!command.contains('\0'), "Invalid command");
        // The old command field was freely editable, including for imported
        // entries. Require the entire launcher-generated command to match.
        let (source, key, target) = identify(&self.source, &self.game_id, command);
        let available = !self.blacklisted
            && !matches!(
                target,
                Target::Itch(_) | Target::Review(_) | Target::Unsupported
            );
        Ok(Game {
            id: uid(),
            added: self.added,
            last_played: (self.last_played > 0).then_some(self.last_played),
            prefs: Prefs {
                // The GTK editor changed these values in place. Keep them as
                // preferences when reconnecting a migrated source profile.
                title: Source::SCANNABLE
                    .contains(&source)
                    .then(|| self.name.clone()),
                developer: self
                    .developer
                    .clone()
                    .filter(|_| Source::SCANNABLE.contains(&source)),
                target: matches!(target, Target::Review(_)).then(|| target.clone()),
                hidden: self.hidden || self.blacklisted,
                favorite: self.favorite,
                gpu: self.dedicated_gpu,
                ..Default::default()
            },
            entry: Candidate {
                profile: format!("legacy-{dataset}-{source:?}"),
                key,
                source,
                available,
                data: Metadata {
                    title: self.name,
                    developer: self.developer.unwrap_or_default(),
                    target,
                    ..Default::default()
                },
            },
            ..Default::default()
        })
    }
}

fn identify(source: &str, game_id: &str, command: String) -> (Source, String, Target) {
    let id = game_id
        .strip_prefix(source)
        .and_then(|v| v.strip_prefix('_'))
        .unwrap_or("");
    let (kind, key, target, expected) = match source {
        "steam" => (
            Source::Steam,
            id.to_owned(),
            Target::Steam(id.into()),
            format!("steam://rungameid/{id}"),
        ),
        name if name.starts_with("lutris_") => (
            Source::Lutris,
            id.to_owned(),
            Target::Lutris(id.into()),
            format!("lutris:rungameid/{id}"),
        ),
        "heroic_epic" | "heroic_gog" | "heroic_amazon" | "heroic_sideload" => {
            let store = match source {
                "heroic_epic" => "legendary",
                "heroic_gog" => "gog",
                "heroic_amazon" => "nile",
                _ => "sideload",
            };
            (
                Source::Heroic,
                format!("{store}:{id}"),
                Target::Heroic {
                    store: store.into(),
                    id: id.into(),
                },
                format!("heroic://launch/{store}/{id}"),
            )
        }
        "itch" => {
            let cave = command
                .strip_prefix("xdg-open itch://caves/")
                .and_then(|v| v.strip_suffix("/launch"))
                .filter(|v| safe_id(v))
                .unwrap_or("");
            (
                Source::Itch,
                cave.to_owned(),
                Target::Itch(id.into()),
                format!("itch://caves/{cave}/launch"),
            )
        }
        "imported" => return (Source::Manual, game_id.into(), Target::Review(command)),
        _ => return (Source::Legacy, game_id.into(), Target::Review(command)),
    };
    if key.is_empty() || validate(&target).is_err() {
        return (kind, game_id.into(), Target::Review(command));
    }
    if command != format!("xdg-open {expected}") {
        return (kind, key, Target::Review(command));
    }
    (kind, key, target)
}
