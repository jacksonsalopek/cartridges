use anyhow::{Context, Result};
use cartridges::model::{View, uid};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

pub const APP_ID: &str = "io.github.jsalopek.Cartridges";
#[derive(Default, Deserialize, Serialize)]
struct Preferences {
    list: bool,
    collapsed: bool,
}

#[derive(Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub cache: PathBuf,
    config: PathBuf,
}
impl Paths {
    pub fn for_root(root: Option<&Path>) -> Result<Self> {
        let paths = Self::resolve(root)?;
        for path in root
            .into_iter()
            .chain([paths.data.as_path(), &paths.cache, &paths.config])
        {
            fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(path)?;
            anyhow::ensure!(
                path.symlink_metadata()?.is_dir(),
                "Expected a private local library directory"
            );
        }
        Ok(paths)
    }
    pub fn resolve(root: Option<&Path>) -> Result<Self> {
        if let Some(root) = root {
            let root = std::path::absolute(root)?;
            return Ok(Self {
                data: root.join("data"),
                cache: root.join("cache"),
                config: root.join("config"),
            });
        }
        let home = PathBuf::from(env::var_os("HOME").context("HOME is unavailable")?);
        let path = |key: &str, fallback: &str| {
            env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
                .join(APP_ID)
        };
        Ok(Self {
            data: path("XDG_DATA_HOME", ".local/share"),
            cache: path("XDG_CACHE_HOME", ".cache"),
            config: path("XDG_CONFIG_HOME", ".config"),
        })
    }

    pub fn ensure_separate(&self, source: &Path) -> Result<()> {
        let source = source
            .canonicalize()
            .context("Choose a readable GTK library")?;
        for path in [&self.data, &self.cache, &self.config] {
            // Resolve existing parents even when the new leaf does not exist yet.
            anyhow::ensure!(
                !path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir),
                "Use a library path without parent references"
            );
            let parent = path
                .ancestors()
                .find(|p| p.exists())
                .context("Missing destination parent")?;
            let dest = parent.canonicalize()?.join(path.strip_prefix(parent)?);
            anyhow::ensure!(
                !dest.starts_with(&source) && !source.starts_with(&dest),
                "The original and destination library folders must be separate"
            );
        }
        Ok(())
    }
    pub fn view(&self) -> View {
        let p: Preferences = fs::read(self.config.join("view.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        View {
            list: p.list,
            collapsed: p.collapsed,
            ..View::default()
        }
    }
    pub fn save(&self, v: &View) -> Result<()> {
        let temp = self.config.join(uid());
        fs::write(
            &temp,
            serde_json::to_vec(&Preferences {
                list: v.list,
                collapsed: v.collapsed,
            })?,
        )?;
        fs::rename(temp, self.config.join("view.json"))?;
        Ok(())
    }
}
