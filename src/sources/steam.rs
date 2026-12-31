mod appinfo;
use super::{Reader, artwork, child_directory};
use crate::{
    launch::decimal,
    model::{Metadata, Target},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    str::Chars,
};

// The ACF/VDF formats are nested KeyValues. Reading only top-level fields
// prevents a depot or nested config key from overriding the app identity.
type Fields = BTreeMap<String, Value>;
enum Value {
    Text(String),
    Object(Fields),
}

impl Value {
    fn text(&self) -> Option<&str> {
        if let Self::Text(value) = self {
            Some(value)
        } else {
            None
        }
    }
}

struct Kv<'a>(Chars<'a>);
impl<'a> Kv<'a> {
    fn parse(input: &'a str, root: &str) -> Result<Fields> {
        let mut kv = Self(input.trim_start_matches('\u{feff}').chars());
        ensure!(
            kv.next() == Some('"')
                && kv.string()?.eq_ignore_ascii_case(root)
                && kv.next() == Some('{'),
            "Invalid header"
        );
        let fields = kv.fields(0)?;
        ensure!(kv.next().is_none(), "Unexpected extra data");
        Ok(fields)
    }

    fn next(&mut self) -> Option<char> {
        loop {
            let c = self.0.find(|c| !c.is_whitespace())?;
            if c == '/' && self.0.as_str().starts_with('/') {
                self.0.find(|&c| c == '\n');
            } else {
                return Some(c);
            }
        }
    }

    fn string(&mut self) -> Result<String> {
        let mut s = String::new();
        while let Some(ch) = self.0.next() {
            match ch {
                '"' => return Ok(s),
                '\\' => match self.0.next().context("Incomplete escape")? {
                    c @ ('\\' | '"') => s.push(c),
                    c => {
                        s.push('\\');
                        s.push(c)
                    }
                },
                _ => s.push(ch),
            }
        }
        bail!("Unclosed string")
    }

    fn fields(&mut self, depth: usize) -> Result<Fields> {
        ensure!(depth < 32, "Too many nested objects");
        let mut fields = Fields::new();
        loop {
            match self.next() {
                Some('}') => return Ok(fields),
                Some('"') => {
                    let key = self.string()?.to_ascii_lowercase();
                    let value = match self.next() {
                        Some('{') => Value::Object(self.fields(depth + 1)?),
                        Some('"') => Value::Text(self.string()?),
                        _ => bail!("Missing value"),
                    };
                    ensure!(
                        fields.insert(key, value).is_none(),
                        "Duplicate metadata field"
                    );
                }
                _ => bail!("Invalid object"),
            }
        }
    }
}

impl Reader<'_> {
    pub(super) fn steam_dirs(&mut self, apps: &Path) -> Result<Vec<PathBuf>> {
        let mut dirs = vec![apps.to_owned()];
        let vdf = apps.join("libraryfolders.vdf");
        if vdf
            .try_exists()
            .context("Cannot access Steam library locations")?
        {
            let text = self
                .read_text(apps, &vdf, 16 * 1024 * 1024)
                .context("Cannot read Steam library locations")?;
            for (key, value) in
                Kv::parse(&text, "libraryfolders").context("Invalid Steam library locations")?
            {
                if key.parse::<u32>().is_err() {
                    continue;
                }
                let folder = match &value {
                    Value::Object(fields) => fields.get("path").and_then(Value::text),
                    Value::Text(path) => Some(path.as_str()),
                };
                match folder.map(Path::new) {
                    Some(path) if path.is_absolute() => dirs.push(path.join("steamapps")),
                    _ => self
                        .out
                        .invalid
                        .push("Invalid Steam library location".into()),
                }
            }
        }
        Ok(dirs)
    }

    pub(super) fn steam(&mut self) -> Result<()> {
        let apps = if self.root.ends_with("steamapps") {
            self.root.to_owned()
        } else {
            self.root.join("steamapps")
        };
        let steam = apps.parent().context("Choose a Steam folder")?;
        let dirs = self.steam_dirs(&apps)?;
        let mut seen = HashSet::new();
        for dir in dirs {
            self.check()?;
            if !seen.insert(dir.canonicalize().unwrap_or_else(|_| dir.clone())) {
                continue;
            }
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) if dir != apps => {
                    self.out
                        .invalid
                        .push("A Steam library folder is unavailable".into());
                    continue;
                }
                Err(e) => {
                    return Err(e)
                        .context("Cannot read steamapps. Choose the Steam folder or retry");
                }
            };
            for item in entries {
                self.check()?;
                let item = item.context("Cannot read the Steam manifest list")?;
                let filename = item.file_name();
                let Some(id) = filename
                    .to_str()
                    .and_then(|s| s.strip_prefix("appmanifest_"))
                    .and_then(|s| s.strip_suffix(".acf"))
                else {
                    continue;
                };
                if self.steam_record(steam, &dir, &item.path(), id).is_err() {
                    self.out
                        .invalid
                        .push("Invalid or unreadable Steam manifest".into());
                }
            }
        }
        appinfo::enrich(steam, &mut self.out.entries, self.cancel);
        Ok(())
    }

    fn steam_record(&mut self, steam: &Path, apps: &Path, path: &Path, id: &str) -> Result<()> {
        let fields = Kv::parse(&self.read_text(apps, path, 4 * 1024 * 1024)?, "AppState")?;
        let value = |key: &str| fields.get(key).and_then(Value::text);
        ensure!(
            decimal(id) && value("appid") == Some(id),
            "Mismatched App ID"
        );
        let title = value("name").context("Missing name")?;
        // Steamworks Common Redistributables. A title prefix alone cannot
        // establish that another manifest describes a tool rather than a game.
        if id == "228980" {
            return Ok(());
        }
        let flags = value("stateflags")
            .context("Missing installation state")?
            .parse::<u32>()?;
        let installed = flags & 4 != 0
            && flags & 1 == 0
            && value("installdir")
                .map(|s| child_directory(&apps.join("common"), s))
                .transpose()?
                .unwrap_or(true);
        let cache = steam.join("appcache/librarycache");
        let cover = steam_cover(&cache, id);
        let last_played = value("lastplayed")
            .and_then(|s| s.parse().ok())
            .filter(|&n| n > 0);
        self.add(
            id.into(),
            Metadata {
                title: title.into(),
                cover,
                last_played,
                target: Target::Steam(id.into()),
                ..Default::default()
            },
            installed,
        );
        Ok(())
    }
}

fn steam_cover(cache: &Path, id: &str) -> Option<PathBuf> {
    let dir = cache.join(id);
    let portrait = |dir: &Path| {
        [
            "library_600x900.jpg",
            "library_capsule.jpg",
            "library_capsule.png",
        ]
        .into_iter()
        .find_map(|name| artwork(cache, dir.join(name)))
    };
    if let Some(cover) =
        portrait(&dir).or_else(|| artwork(cache, cache.join(format!("{id}_library_600x900.jpg"))))
    {
        return Some(cover);
    }
    // Newer Steam caches put individual assets in content-hash directories.
    // Search one level only, never recursing through arbitrary links.
    if !dir
        .canonicalize()
        .ok()?
        .starts_with(cache.canonicalize().ok()?)
    {
        return None;
    }
    fs::read_dir(dir)
        .ok()?
        .take(128)
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            name.len() == 40
                && name.as_encoded_bytes().iter().all(u8::is_ascii_hexdigit)
                && entry.file_type().is_ok_and(|ty| ty.is_dir())
        })
        .filter_map(|entry| portrait(&entry.path()))
        .min()
}
