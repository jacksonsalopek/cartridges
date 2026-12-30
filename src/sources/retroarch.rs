//! Modern JSON playlists. Only RetroArch directory settings are read from
//! the config. Never load a core, interpret commands or process includes.
use super::{Reader, artwork};
use crate::{
    launch::retroarch_files,
    model::{Metadata, Target, retroarch_key},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
struct Playlist {
    default_core_path: Option<String>,
    items: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Row {
    Item {
        path: String,
        label: String,
        core_path: Option<String>,
    },
    Invalid(serde::de::IgnoredAny),
}

struct Locations {
    root: PathBuf,
    cores: PathBuf,
    playlists: PathBuf,
    thumbnails: PathBuf,
}

impl Locations {
    fn parse(root: &Path, text: &str) -> Result<Self> {
        let mut slots = [None, None, None];
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let index = match key.trim() {
                "libretro_directory" => 0,
                "playlist_directory" => 1,
                "thumbnails_directory" => 2,
                _ => continue,
            };
            let value = value.trim();
            let value = if let Some(quoted) = value.strip_prefix('"') {
                quoted
                    .split_once('"')
                    .context("Invalid RetroArch directory")?
                    .0
            } else {
                value
            };
            ensure!(
                slots[index].replace(value).is_none(),
                "Duplicate RetroArch directory setting"
            );
        }
        let dir = |index: usize, default: &str| match slots[index] {
            None | Some("" | "default") => Ok(root.join(default)),
            Some(value) => expand(root, value),
        };
        Ok(Self {
            root: root.to_owned(),
            cores: dir(0, "cores")?,
            playlists: dir(1, "playlists")?,
            thumbnails: dir(2, "thumbnails")?,
        })
    }
}

fn expand(base: &Path, value: &str) -> Result<PathBuf> {
    ensure!(
        !value.is_empty() && value.len() <= 4096 && !value.contains(['\0', '\n', '\r']),
        "Invalid path"
    );
    let path = Path::new(value);
    let path = if let Ok(rest) = path.strip_prefix("~") {
        glib::home_dir().join(rest)
    } else if let Ok(rest) = path.strip_prefix(":") {
        base.join(rest)
    } else {
        base.join(path)
    };
    ensure!(
        !path.components().any(|c| c == Component::ParentDir),
        "Invalid relative RetroArch path"
    );
    Ok(path)
}

impl Reader<'_> {
    pub(super) fn retroarch(&mut self) -> Result<()> {
        let root = if self.root.is_file() {
            self.root.parent().context("Invalid RetroArch location")?
        } else {
            self.root
        };
        let config = root.join("retroarch.cfg");
        let text = if config.try_exists()? {
            self.read_text(root, &config, 4 << 20)
                .context("Cannot read retroarch.cfg")?
        } else {
            String::new()
        };
        let dirs = Locations::parse(root, &text)?;
        let files = fs::read_dir(&dirs.playlists)
            .context("Cannot read RetroArch playlists. Check the configuration folder")?;
        for (index, file) in files.enumerate() {
            self.check()?;
            ensure!(
                index < 10_000,
                "Too many files in the RetroArch playlists folder"
            );
            let path = file?.path();
            if path.extension().is_none_or(|ext| ext != "lpl") {
                continue;
            }
            let Some(platform) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !matches!(*s, "." | ".."))
            else {
                self.out
                    .invalid
                    .push("Invalid RetroArch playlist name".into());
                continue;
            };
            let Ok(list) = self
                .read_text(&dirs.playlists, &path, 16 << 20)
                .and_then(|s| {
                    Ok(serde_json::from_str::<Playlist>(
                        s.trim_start_matches('\u{feff}'),
                    )?)
                })
            else {
                self.out
                    .invalid
                    .push("Unreadable RetroArch playlist. Save as JSON and retry".into());
                continue;
            };
            for row in list.items {
                self.check()?;
                if let Err(error) =
                    self.retroarch_item(&dirs, platform, list.default_core_path.as_deref(), row)
                {
                    self.out.invalid.push(error.to_string());
                }
            }
        }
        Ok(())
    }

    fn retroarch_item(
        &mut self,
        dirs: &Locations,
        platform: &str,
        default: Option<&str>,
        row: Row,
    ) -> Result<()> {
        let Row::Item {
            path,
            label,
            core_path,
        } = row
        else {
            anyhow::bail!("Malformed RetroArch playlist item");
        };
        ensure!(label.len() <= 4096, "Invalid RetroArch title");
        let selected = [core_path.as_deref(), default]
            .into_iter()
            .flatten()
            .find(|s| !matches!(*s, "" | "DETECT"))
            .context("Choose a core in RetroArch and retry")?;
        ensure!(selected.len() <= 4096, "Invalid RetroArch core");
        let core = if Path::new(selected).components().count() == 1 {
            dirs.cores.join(selected)
        } else {
            expand(&dirs.root, selected)?
        };
        ensure!(
            Path::new(&path).is_absolute() || path.starts_with("~/") || path.starts_with(":/"),
            "Invalid RetroArch content path"
        );
        let mut rom = expand(&dirs.root, &path)?;
        let core_present = core
            .try_exists()
            .context("Cannot access the RetroArch core")?;
        let rom_present = rom
            .try_exists()
            .context("Cannot access RetroArch content")?;
        if core_present
            && !rom_present
            && core.ends_with("rpcs3_launcher_libretro.so")
            && let Some(found) = self.recover_eboot(&rom)
        {
            rom = found;
        }
        let available = retroarch_files(&dirs.root, &core, &rom);
        let name = label.replace(
            ['&', '*', '/', ':', '\u{60}', '<', '>', '?', '\\', '|'],
            "_",
        );
        let art_dir = dirs.thumbnails.join(platform).join("Named_Boxarts");
        let cover = artwork(&dirs.thumbnails, art_dir.join(format!("{name}.png")));
        self.add(
            retroarch_key(&path),
            Metadata {
                title: label,
                platform: Some(platform.to_owned()),
                cover,
                target: Target::RetroArch {
                    core,
                    rom,
                    flatpak: dirs
                        .root
                        .ends_with("org.libretro.RetroArch/config/retroarch"),
                },
                ..Default::default()
            },
            available,
        );
        Ok(())
    }

    /// Some disc dumps add one wrapper directory below the title. Never
    /// search siblings, descend recursively, follow aliases or pick a winner.
    fn recover_eboot(&self, rom: &Path) -> Option<PathBuf> {
        let suffix = Path::new("PS3_GAME/USRDIR/EBOOT.BIN");
        let title = rom.ancestors().nth(3)?;
        if !rom.ends_with(suffix) || title.file_name().is_none() {
            return None;
        }
        if !title.symlink_metadata().ok()?.is_dir() {
            return None;
        }
        let real = title.canonicalize().ok()?;
        let mut found = None;
        for (i, entry) in fs::read_dir(title).ok()?.enumerate() {
            if i >= 256 || self.check().is_err() {
                return None;
            }
            let entry = entry.ok()?;
            if !entry.file_type().ok()?.is_dir() {
                continue;
            }
            let candidate = entry.path().join(suffix);
            match candidate.metadata() {
                Ok(meta) if meta.is_file() => {
                    if found.is_some()
                        || candidate.canonicalize().ok()?
                            != real.join(entry.file_name()).join(suffix)
                    {
                        return None;
                    }
                    found = Some(candidate);
                }
                Ok(_) => continue,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(_) => return None,
            }
        }
        found
    }
}
