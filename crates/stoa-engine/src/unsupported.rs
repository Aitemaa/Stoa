use std::{io::Write, path::PathBuf, sync::atomic::AtomicBool};

use stoa_core::Installed;

use crate::{Error, Fetch, Job, OldApp, Outcome, Paths, Result, catalog::App};

struct NoFetch;

impl Fetch for NoFetch {
    fn get(&self, _: &str, _: u64, _: &mut dyn Write, _: &AtomicBool) -> Result<()> {
        unsupported()
    }
}

fn unsupported<T>() -> Result<T> {
    Err(Error::Failed(
        "Stoa doesn't work on this system yet.".into(),
    ))
}

pub fn fetcher() -> Box<dyn Fetch> {
    Box::new(NoFetch)
}

pub fn is_available(_: &App) -> bool {
    false
}

pub fn recover(_: &Paths) -> Result<()> {
    Ok(())
}

pub fn find(_: &Paths, _: &App) -> Result<Option<(Installed, PathBuf)>> {
    Ok(None)
}

pub fn is_running(_: &Paths, _: &App) -> bool {
    false
}

pub fn can_close(_: &App) -> bool {
    false
}

pub fn install(_: &Paths, _: &dyn Fetch, _: &App, _: &mut Job) -> Result<Outcome> {
    unsupported()
}

pub fn uninstall(_: &Paths, _: &App, _: &mut Job) -> Result<Vec<PathBuf>> {
    unsupported()
}

pub fn open(_: &std::path::Path) -> Result<()> {
    unsupported()
}

pub fn remove_old(_: &Paths, _: &OldApp) -> Result<()> {
    unsupported()
}
