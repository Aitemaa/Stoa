use std::{env, path::PathBuf};

use crate::{Error, Result};

#[derive(Clone, Debug)]
pub struct Paths {
    pub bin: PathBuf,
    pub share: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Self> {
        let home = env::home_dir()
            .filter(|h| h.is_absolute())
            .ok_or_else(|| Error::Failed("Couldn't find your home folder.".into()))?;
        let xdg = |name: &str, fallback: &str| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        Ok(Self {
            bin: xdg("XDG_BIN_HOME", ".local/bin"),
            share: xdg("XDG_DATA_HOME", ".local/share"),
            config: xdg("XDG_CONFIG_HOME", ".config"),
            state: xdg("XDG_STATE_HOME", ".local/state"),
            cache: xdg("XDG_CACHE_HOME", ".cache"),
        })
    }

    pub fn own_state(&self) -> PathBuf {
        self.state.join("stoa")
    }

    pub fn own_data(&self) -> PathBuf {
        self.share.join("stoa")
    }

    pub fn downloads(&self) -> PathBuf {
        self.cache.join("stoa/downloads")
    }

    pub fn user_data(&self, id: &str) -> Vec<PathBuf> {
        let mut capitalised = id.to_string();
        capitalised[..1].make_ascii_uppercase();
        let names = [id.to_string(), format!("io.github.aitemaa.{id}")];
        [&self.config, &self.share, &self.state]
            .into_iter()
            .flat_map(|base| names.iter().map(|name| base.join(name)))
            .chain([self.config.join(format!("autostart/{capitalised}.desktop"))])
            .filter(|path| path.exists())
            .collect()
    }
}
