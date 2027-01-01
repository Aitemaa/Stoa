use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

use stoa_core::{AppState, Installed, Version};

use crate::{
    Error, Fetch, Lock, OldApp, Paths, Result,
    catalog::{self, App, Catalog},
    legacy, platform,
    store::{self, CheckState, Settings},
};

const CATALOG_URL: &str = "https://aitemaa.github.io/Stoa/catalog.v1";
const MAX_CATALOG: u64 = 1 << 20;
const CHECK_EVERY: u64 = 6 * 60 * 60;

pub struct Engine {
    paths: Paths,
    fetch: Box<dyn Fetch>,
    keys: Vec<String>,
    program: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Downloading { done: u64, total: u64 },
    Closing,
    Installing,
}

pub struct Job<'a> {
    pub close_running: bool,
    pub choices: Option<&'a [String]>,
    pub cancel: &'a AtomicBool,
    pub progress: &'a mut dyn FnMut(Step),
}

#[derive(Clone, Debug)]
pub struct Installation {
    pub installed: Option<Installed>,
    pub path: Option<PathBuf>,
    pub state: AppState,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub reopened: bool,
    /// Stoa's own installer has started and waits for this program to end.
    pub is_finishing: bool,
}

#[derive(Debug, Default)]
pub struct Removed {
    pub changed_files: Vec<PathBuf>,
    pub user_data: Vec<PathBuf>,
}

impl Engine {
    pub fn from_env() -> Result<Self> {
        #[cfg(feature = "test-catalog")]
        if let Some(engine) = crate::test_catalog::engine() {
            return engine;
        }
        let keys = catalog::TRUSTED_KEYS.map(String::from).to_vec();
        Ok(Self::new(Paths::from_env()?, platform::fetcher(), keys))
    }

    pub fn new(paths: Paths, fetch: Box<dyn Fetch>, keys: Vec<String>) -> Self {
        Self {
            paths,
            fetch,
            keys,
            program: env::current_exe().unwrap_or_default(),
        }
    }

    pub fn running_from(self, program: PathBuf) -> Self {
        Self { program, ..self }
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn cached_catalog(&self) -> Option<Catalog> {
        self.verify(&fs::read(store::catalog_path(&self.paths)).ok()?)
            .ok()
    }

    pub fn last_check(&self) -> Option<u64> {
        let state: CheckState = store::load(&store::check_state_path(&self.paths)).ok()?;
        (state.last_check > 0).then_some(state.last_check)
    }

    pub fn check_is_due(&self) -> bool {
        self.last_check()
            .is_none_or(|last| now().checked_sub(last).is_none_or(|age| age >= CHECK_EVERY))
    }

    pub fn refresh(&self, cancel: &AtomicBool) -> Result<Catalog> {
        let mut bytes = Vec::new();
        self.fetch
            .get(CATALOG_URL, MAX_CATALOG, &mut bytes, cancel)?;
        let catalog = self.verify(&bytes)?;
        let state_path = store::check_state_path(&self.paths);
        let mut state: CheckState = store::load(&state_path).unwrap_or_default();
        if catalog.serial < state.highest_serial {
            return Err(Error::Verification(
                "the catalog is older than one Stoa has already seen".into(),
            ));
        }
        store::write_atomic(&store::catalog_path(&self.paths), &bytes)?;
        state.highest_serial = catalog.serial;
        state.last_check = now();
        store::save(&state_path, &state)?;
        Ok(catalog)
    }

    pub fn lock(&self) -> Result<Lock> {
        let lock = Lock::take(&self.paths)?;
        platform::recover(&self.paths)?;
        Ok(lock)
    }

    pub fn inspect(&self, app: &App) -> Result<Installation> {
        let found = if app.is_own() {
            Some(self.find_own(app)?)
        } else {
            platform::find(&self.paths, app)?
        };
        let (installed, path) = match found {
            Some((installed, path)) => (Some(installed), Some(path)),
            None => (None, None),
        };
        let state = AppState::of(installed, latest(app)?, platform::is_available(app));
        Ok(Installation {
            installed,
            path,
            state,
        })
    }

    fn find_own(&self, app: &App) -> Result<(Installed, PathBuf)> {
        let installed = Installed {
            owner: platform::own_owner(&self.paths, app, &self.program)?,
            version: env!("CARGO_PKG_VERSION").parse().ok(),
        };
        let window = format!("{}{}", app.id, env::consts::EXE_SUFFIX);
        Ok((installed, self.program.with_file_name(window)))
    }

    pub fn is_running(&self, app: &App) -> bool {
        !app.is_own() && platform::is_running(&self.paths, app)
    }

    pub fn can_close(&self, app: &App) -> bool {
        platform::can_close(&self.paths, app)
    }

    pub fn install(&self, _lock: &Lock, app: &App, job: &mut Job) -> Result<Outcome> {
        match self.inspect(app)?.state {
            AppState::ManagedByPacman => Err(Error::NotOurs(format!(
                "{} is managed by pacman. Update it with pacman.",
                app.name
            ))),
            AppState::InstalledElsewhere if app.is_own() => Err(Error::NotOurs(format!(
                "This copy of {} can't update itself, because it was not installed. Get the new version at {}/releases/latest.",
                app.name, app.repo
            ))),
            AppState::InstalledElsewhere => Err(Error::NotOurs(format!(
                "{} is already installed in a folder Stoa doesn't manage. Remove that copy first.",
                app.name
            ))),
            _ if app.is_own() => {
                platform::update_own(&self.paths, self.fetch.as_ref(), app, job, &self.program)
            }
            _ => platform::install(&self.paths, self.fetch.as_ref(), app, job),
        }
    }

    pub fn uninstall(&self, _lock: &Lock, app: &App, job: &mut Job) -> Result<Removed> {
        let changed_files = platform::uninstall(&self.paths, app, job)?;
        Ok(Removed {
            changed_files,
            user_data: self.paths.user_data(&app.id),
        })
    }

    pub fn open(&self, app: &App) -> Result<()> {
        let path = self.inspect(app)?.path;
        platform::open(&path.ok_or_else(|| Error::NotInstalled(app.name.clone()))?)
    }

    /// Starts the version that replaced this one. Windows leaves that to the installer.
    pub fn start_updated(&self, version: &str) -> Result<()> {
        platform::start_updated(&self.program, version)
    }

    pub fn open_link(&self, url: &str) -> Result<()> {
        if !url.starts_with("https://") {
            return Err(Error::Failed(format!("{url} is not a web address.")));
        }
        platform::show(url.as_ref())
    }

    pub fn open_file(&self, file: &Path) -> Result<()> {
        platform::show(file.as_os_str())
    }

    pub fn user_data(&self, app: &App) -> Vec<PathBuf> {
        self.paths.user_data(&app.id)
    }

    pub fn settings(&self) -> Settings {
        store::load(&store::settings_path(&self.paths)).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        store::save(&store::settings_path(&self.paths), settings)
    }

    pub fn old_apps(&self) -> Vec<OldApp> {
        legacy::find(&self.paths)
    }

    pub fn remove_old(&self, _lock: &Lock, old: &OldApp) -> Result<()> {
        platform::remove_old(&self.paths, old)
    }

    fn verify(&self, bytes: &[u8]) -> Result<Catalog> {
        let keys: Vec<&str> = self.keys.iter().map(String::as_str).collect();
        Ok(catalog::open_with(bytes, &keys)?)
    }
}

fn latest(app: &App) -> Result<Version> {
    app.version
        .parse()
        .map_err(|e| Error::Failed(format!("{}: {e}", app.name)))
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
