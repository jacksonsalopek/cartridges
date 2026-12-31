use super::{Reader, artwork, installation};
use crate::model::{Metadata, Target};
use anyhow::{Context, Result, ensure};
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Only installation indexes establish membership. The store cache can
/// describe the user's entire account and is optional enrichment only.
const STORES: [(&str, &str, &str); 4] = [
    (
        "legendary",
        "legendaryConfig/legendary/installed.json",
        "store_cache/legendary_library.json",
    ),
    (
        "gog",
        "gog_store/installed.json",
        "store_cache/gog_library.json",
    ),
    (
        "nile",
        "nile_config/nile/installed.json",
        "store_cache/nile_library.json",
    ),
    ("sideload", "sideload_apps/library.json", ""),
];

impl Reader<'_> {
    pub(super) fn heroic(&mut self) -> Result<()> {
        let mut found = false;
        for (store, install, cache) in STORES {
            self.check()?;
            let path = self.root.join(install);
            if !path
                .try_exists()
                .context("Cannot access Heroic installation records")?
            {
                continue;
            }
            found = true;
            if self.heroic_store(store, &path, cache).is_err() {
                self.out
                    .invalid
                    .push(format!("Cannot read Heroic {store} installation records"));
            }
        }
        ensure!(
            found,
            "No Heroic installation records. Choose the Heroic configuration folder"
        );
        Ok(())
    }

    fn json(&self, path: &Path) -> Result<Value> {
        Ok(serde_json::from_str(&self.read_text(
            self.root,
            path,
            32 * 1024 * 1024,
        )?)?)
    }

    fn heroic_store(&mut self, store: &str, install: &Path, cache: &str) -> Result<()> {
        let installed = if store == "legendary" {
            let text = self.read_text(self.root, install, 32 * 1024 * 1024)?;
            let mut input = serde_json::Deserializer::from_str(&text);
            let records = input.deserialize_map(EpicIndex)?;
            input.end()?;
            records
        } else {
            self.json(install)?
        };
        let library = if cache.is_empty() {
            None
        } else {
            self.json(&self.root.join(cache)).ok()
        };
        let known: HashMap<String, &Value> = library
            .as_ref()
            .and_then(|v| {
                v.get("library")
                    .or_else(|| v.get("games"))
                    .unwrap_or(v)
                    .as_array()
            })
            .into_iter()
            .flatten()
            .filter_map(|v| Some((app_id(v)?, v)))
            .collect();

        if store == "legendary" {
            for (id, info) in installed
                .as_object()
                .context("Invalid Epic installation index")?
            {
                self.check()?;
                if !info.is_object() || app_id(info).is_some_and(|app| app != *id) {
                    self.out
                        .invalid
                        .push("Invalid or conflicting Epic app ID".into());
                    continue;
                }
                self.heroic_entry(store, id, info, known.get(id).copied());
            }
        } else {
            let games = match store {
                "gog" => &installed["installed"],
                "sideload" => &installed["games"],
                _ => &installed,
            };
            for info in games
                .as_array()
                .context("Invalid Heroic installation list")?
            {
                self.check()?;
                let Some(id) = app_id(info) else {
                    self.out.invalid.push("Missing Heroic app ID".into());
                    continue;
                };
                self.heroic_entry(store, &id, info, known.get(&id).copied());
            }
        }
        Ok(())
    }

    fn heroic_entry(&mut self, store: &str, id: &str, record: &Value, details: Option<&Value>) {
        if record["is_dlc"].as_bool() == Some(true)
            || record["is_installed"].as_bool() == Some(false)
        {
            return;
        }
        let text = |key: &str| {
            record[key]
                .as_str()
                .or_else(|| details.and_then(|v| v[key].as_str()))
        };
        let folder = record["install_path"]
            .as_str()
            .or_else(|| record["path"].as_str())
            .or_else(|| record.pointer("/install/install_path")?.as_str())
            .map(Path::new);
        let mut available = record["needs_verification"].as_bool() != Some(true);
        if let Some(path) = folder {
            match installation(path) {
                Ok(exists) => {
                    available &= exists && !(store == "gog" && path.join(".gogdl-resume").exists())
                }
                Err(_) => {
                    self.out
                        .invalid
                        .push("Cannot access a Heroic installation folder".into());
                    return;
                }
            }
        }
        let title = text("title")
            .or_else(|| record.pointer("/product/title")?.as_str())
            .or_else(|| folder?.file_name()?.to_str())
            .unwrap_or_default();
        // Bound optional fields before copying. A giant store description
        // must not cause a SQLite row-size failure for the whole batch.
        let field =
            |key: &str, limit: usize| text(key).filter(|v| v.len() <= limit && !v.contains('\0'));
        let cover = field("art_square", 8192).and_then(|art| heroic_cover(self.root, store, art));
        let data = Metadata {
            title: title.into(),
            developer: field("developer", 4096).unwrap_or_default().into(),
            description: field("description", 64 * 1024).unwrap_or_default().into(),
            cover,
            target: Target::Heroic {
                store: store.into(),
                id: id.into(),
            },
            ..Default::default()
        };
        self.add(format!("{store}:{id}"), data, available);
    }
}

// serde_json::Value would otherwise silently replace a duplicate map key.
// Epic uses these top-level keys as installation identities.
struct EpicIndex;
impl<'de> Visitor<'de> for EpicIndex {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Epic installations keyed by unique app ID")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut entries = serde_json::Map::new();
        while let Some((key, value)) = map.next_entry()? {
            if entries.insert(key, value).is_some() {
                return Err(serde::de::Error::custom("Ambiguous Epic application ID"));
            }
        }
        Ok(Value::Object(entries))
    }
}

fn app_id(v: &Value) -> Option<String> {
    let key = v
        .get("app_name")
        .or_else(|| v.get("appName"))
        .or_else(|| v.get("id"))?;
    key.as_str()
        .map(str::to_owned)
        .or_else(|| key.as_u64().map(|n| n.to_string()))
}

fn heroic_cover(root: &Path, store: &str, url: &str) -> Option<PathBuf> {
    let cache = root.join("images-cache");
    // Heroic indexes local files by a hash of their original request URL.
    // No URL from a store is ever fetched by this adapter.
    let suffix = if store == "legendary" {
        "?h=400&resize=1&w=300"
    } else {
        ""
    };
    let digest = glib::compute_checksum_for_data(
        glib::ChecksumType::Sha256,
        format!("{url}{suffix}").as_bytes(),
    )?;
    artwork(&cache, cache.join(digest.as_str()))
}

pub(super) fn index_directories(root: &Path) -> Vec<PathBuf> {
    STORES
        .iter()
        .filter_map(|(_, install, _)| Path::new(install).parent().map(|dir| root.join(dir)))
        .collect()
}
