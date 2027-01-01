use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::records::{Record, RecordedFile, Records};
use crate::{Error, Paths, Result, download::hex, store};

#[derive(Default)]
pub struct Staged {
    files: Vec<StagedFile>,
}

struct StagedFile {
    target: PathBuf,
    size: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Pending {
    app: String,
    previous: Option<Record>,
    files: Vec<PendingFile>,
}

#[derive(Serialize, Deserialize)]
struct PendingFile {
    target: PathBuf,
    replaces: bool,
}

impl Staged {
    pub fn add(&mut self, target: PathBuf, mode: u32, data: &[u8]) -> Result<()> {
        store::make_parent(&target)?;
        let temp = sibling(&target, "stoa-new");
        remove(&temp)?;
        self.files.push(StagedFile {
            size: data.len() as u64,
            sha256: sha256(data),
            target,
        });
        File::options()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&temp)
            .and_then(|mut f| {
                f.write_all(data)?;
                f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))?;
                f.sync_all()
            })
            .map_err(|e| Error::io("write", &temp, &e))
    }

    pub fn commit(mut self, paths: &Paths, app: &str, version: &str) -> Result<()> {
        let mut records = Records::load(paths)?;
        let previous = records.apps.get(app).cloned();
        let mut pending = Vec::new();
        for file in &self.files {
            let existing = file.target.symlink_metadata();
            if existing.as_ref().is_ok_and(|m| m.is_dir()) {
                return Err(Error::Failed(format!(
                    "{} is a folder, so Stoa can't put a file there.",
                    file.target.display()
                )));
            }
            remove(&sibling(&file.target, "stoa-old"))?;
            pending.push(PendingFile {
                target: file.target.clone(),
                replaces: existing.is_ok(),
            });
        }
        store::save(
            &pending_path(paths),
            &Pending {
                app: app.into(),
                previous: previous.clone(),
                files: pending,
            },
        )?;
        let result = self.replace().and_then(|files| {
            let record = Record {
                version: version.into(),
                files,
            };
            records.apps.insert(app.into(), record);
            records.save(paths)
        });
        if let Err(e) = result {
            recover(paths)?;
            return Err(e);
        }
        remove(&pending_path(paths))?;
        for file in &self.files {
            let _ = remove(&sibling(&file.target, "stoa-old"));
        }
        let kept: Vec<&PathBuf> = self.files.iter().map(|f| &f.target).collect();
        for old in previous.iter().flat_map(|r| &r.files) {
            if !kept.contains(&&old.path) && is_unchanged(old) {
                let _ = remove(&old.path);
            }
        }
        self.files.clear();
        Ok(())
    }

    fn replace(&self) -> Result<Vec<RecordedFile>> {
        self.files
            .iter()
            .map(|file| {
                let target = &file.target;
                let old = sibling(target, "stoa-old");
                let result = match keep_old(target, &old) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                    _ => fs::rename(sibling(target, "stoa-new"), target),
                };
                result.map_err(|e| Error::io("replace", target, &e))?;
                Ok(RecordedFile {
                    path: target.clone(),
                    size: file.size,
                    modified: modified(target),
                    sha256: file.sha256.clone(),
                })
            })
            .collect()
    }
}

/// A second name for the same file, so the program is never missing, not even for a moment.
fn keep_old(target: &Path, old: &Path) -> io::Result<()> {
    fs::hard_link(target, old).or_else(|_| fs::rename(target, old))
}

impl Drop for Staged {
    fn drop(&mut self) {
        for file in &self.files {
            let _ = remove(&sibling(&file.target, "stoa-new"));
        }
    }
}

pub fn recover(paths: &Paths) -> Result<()> {
    let journal = pending_path(paths);
    let Some(pending) = store::load::<Option<Pending>>(&journal)? else {
        return Ok(());
    };
    for file in &pending.files {
        let old = sibling(&file.target, "stoa-old");
        if old.symlink_metadata().is_ok() {
            fs::rename(&old, &file.target).map_err(|e| Error::io("restore", &file.target, &e))?;
            remove(&old)?;
        } else if !file.replaces {
            remove(&file.target)?;
        }
        remove(&sibling(&file.target, "stoa-new"))?;
    }
    let mut records = Records::load(paths)?;
    if records.apps.get(&pending.app) != pending.previous.as_ref() {
        match pending.previous {
            Some(previous) => records.apps.insert(pending.app, previous),
            None => records.apps.remove(&pending.app),
        };
        records.save(paths)?;
    }
    remove(&journal)
}

pub fn remove_recorded(paths: &Paths, app: &str, record: &Record) -> Result<Vec<PathBuf>> {
    let mut changed = Vec::new();
    for file in &record.files {
        if file.path.symlink_metadata().is_err() {
            continue;
        }
        if is_unchanged(file) {
            remove(&file.path)?;
        } else {
            changed.push(file.path.clone());
        }
    }
    let mut records = Records::load(paths)?;
    records.apps.remove(app);
    records.save(paths)?;
    Ok(changed)
}

pub fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(Error::io("remove", path, &e)),
        _ => Ok(()),
    }
}

pub fn looks_unchanged(file: &RecordedFile) -> bool {
    file.path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == file.size)
        && modified(&file.path) == file.modified
}

fn is_unchanged(file: &RecordedFile) -> bool {
    file.path.symlink_metadata().is_ok_and(|m| m.is_file())
        && fs::read(&file.path).is_ok_and(|data| sha256(&data) == file.sha256)
}

fn modified(path: &Path) -> u64 {
    path.symlink_metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64)
}

fn pending_path(paths: &Paths) -> PathBuf {
    paths.own_data().join("pending.json")
}

fn sibling(target: &Path, suffix: &str) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(".{name}.{suffix}"))
}

fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
