use anyhow::{Context, Result};
use cartridges::model::{View, uid};
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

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
    pub fn open() -> Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").context("HOME is unavailable")?);
        let path = |key: &str, fallback: &str| {
            env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
                .join(APP_ID)
        };
        let paths = Self {
            data: path("XDG_DATA_HOME", ".local/share"),
            cache: path("XDG_CACHE_HOME", ".cache"),
            config: path("XDG_CONFIG_HOME", ".config"),
        };
        for path in [&paths.data, &paths.cache, &paths.config] {
            fs::create_dir_all(path)?;
        }
        Ok(paths)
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
