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
    #[serde(flatten)]
    sizes: PaneSizes,
}

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq)]
#[serde(default)]
pub struct PaneSizes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details_height: Option<f32>,
    pub details_collapsed: bool,
}

impl Default for PaneSizes {
    fn default() -> Self {
        Self {
            sidebar_width: None,
            details_height: None,
            details_collapsed: true,
        }
    }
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
    fn preferences(&self) -> Preferences {
        fs::read(self.config.join("view.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }
    pub fn sizes(&self) -> PaneSizes {
        self.preferences().sizes
    }
    pub fn view(&self) -> View {
        let p = self.preferences();
        View {
            list: p.list,
            collapsed: p.collapsed,
            ..View::default()
        }
    }
    pub fn save(&self, v: &View) -> Result<()> {
        self.save_with_sizes(v, self.sizes())
    }
    pub fn save_with_sizes(&self, v: &View, sizes: PaneSizes) -> Result<()> {
        let temp = self.config.join(uid());
        fs::write(
            &temp,
            serde_json::to_vec(&Preferences {
                list: v.list,
                collapsed: v.collapsed,
                sizes,
            })?,
        )?;
        fs::rename(temp, self.config.join("view.json"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_preferences_and_view_only_saves_preserve_layout() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = Paths::for_root(Some(dir.path()))?;
        fs::write(
            paths.config.join("view.json"),
            r#"{"list":true,"collapsed":true}"#,
        )?;
        assert_eq!(paths.sizes(), PaneSizes::default());
        let mut view = paths.view();
        assert!(view.list && view.collapsed);
        fs::write(
            paths.config.join("view.json"),
            r#"{"list":true,"collapsed":true,"sidebar_width":382,"details_width":512,"details_collapsed":false}"#,
        )?;
        let mut sizes = paths.sizes();
        assert_eq!(sizes.sidebar_width, Some(382.));
        assert!(!sizes.details_collapsed);
        assert_eq!(sizes.details_height, None);
        sizes.details_height = Some(256.);
        sizes.details_collapsed = true;
        paths.save_with_sizes(&view, sizes)?;
        view.collapsed = false;
        paths.save(&view)?;
        let reopened = Paths::for_root(Some(dir.path()))?;
        assert_eq!(reopened.sizes(), sizes);
        assert!(reopened.view().list && !reopened.view().collapsed);
        Ok(())
    }
}
