use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use crate::catalog::CatalogError;

#[derive(Debug)]
pub enum Error {
    Network(String),
    Verification(String),
    Busy,
    Running(String),
    CannotClose(String),
    NotInstalled(String),
    NotOurs(String),
    Cancelled,
    Failed(String),
    Installer { why: String, log: PathBuf },
}

impl Error {
    pub fn io(what: &str, path: &Path, e: &io::Error) -> Self {
        Self::Failed(format!("Couldn't {what} {}: {e}.", path.display()))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(why) => write!(f, "Couldn't reach GitHub ({why}). Your apps still work."),
            Self::Verification(why) => write!(f, "Stopped for safety: {why}. Nothing was changed."),
            Self::Busy => {
                f.write_str("Another Stoa is changing apps right now. Try again when it's done.")
            }
            Self::Running(name) => write!(f, "{name} is running."),
            Self::CannotClose(name) => write!(f, "{name} is open. Close it and try again."),
            Self::NotInstalled(name) => write!(f, "{name} is not installed."),
            Self::NotOurs(why) | Self::Failed(why) => f.write_str(why),
            Self::Installer { why, log } => write!(f, "{why} Its log is at {}.", log.display()),
            Self::Cancelled => f.write_str("Cancelled. Nothing was changed."),
        }
    }
}

impl std::error::Error for Error {}

impl From<CatalogError> for Error {
    fn from(e: CatalogError) -> Self {
        match e {
            CatalogError::NewerSchema(_) => {
                Self::Failed("Update Stoa to continue. Your apps still work.".into())
            }
            e => Self::Verification(e.to_string()),
        }
    }
}
