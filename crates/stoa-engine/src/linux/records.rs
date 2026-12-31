use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    Paths, Result,
    store::{load, save},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Records {
    pub apps: BTreeMap<String, Record>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub version: String,
    pub files: Vec<RecordedFile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordedFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: u64,
    pub sha256: String,
}

impl Records {
    pub fn load(paths: &Paths) -> Result<Self> {
        load(&path(paths))
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        save(&path(paths), self)
    }
}

fn path(paths: &Paths) -> PathBuf {
    paths.own_data().join("installed.json")
}
