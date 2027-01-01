mod http;
mod process;
mod registry;

use std::{
    ffi::OsStr,
    fs, io,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use stoa_core::{Installed, Owner, Version};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

use crate::{
    Error, Fetch, Job, OldApp, Outcome, Paths, Result, Step,
    catalog::{App, Notice, Task, Windows},
    download::{DownloadFolder, download, hex, mismatch},
    engine::now,
    process::{POLL, quit},
};
use registry::{Entry, Scope};

const SILENT: &str = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART";
const KEPT_LOGS: usize = 10;
const UNINSTALL_LIMIT: Duration = Duration::from_secs(30);

pub fn fetcher() -> Box<dyn Fetch> {
    Box::new(http::WinHttp)
}

pub fn is_available(app: &App) -> bool {
    app.windows.is_some()
}

pub fn choices(app: &App) -> &[Task] {
    app.windows.as_ref().map_or(&[], |w| &w.setup.tasks)
}

pub fn recover(_: &Paths) -> Result<()> {
    Ok(())
}

pub fn find(_: &Paths, app: &App) -> Result<Option<(Installed, PathBuf)>> {
    Ok(entry(app).map(|(windows, entry)| {
        let path = entry.folder.join(&windows.setup.exe);
        let latest = app.version.parse::<Version>().ok();
        let version = entry
            .version
            .parse::<Version>()
            .ok()
            .filter(|v| Some(*v) < latest || is_program(&path));
        let installed = Installed {
            owner: Owner::Stoa,
            version,
        };
        (installed, path)
    }))
}

pub fn own_owner(_: &Paths, app: &App, program: &Path) -> Result<Owner> {
    let is_same = |(_, entry): (&Windows, Entry)| {
        let installed = entry.folder.canonicalize().ok();
        installed.is_some() && installed == program.parent().and_then(|p| p.canonicalize().ok())
    };
    Ok(match entry(app).is_some_and(is_same) {
        true => Owner::Stoa,
        false => Owner::Elsewhere,
    })
}

pub fn update_own(
    paths: &Paths,
    fetch: &dyn Fetch,
    app: &App,
    job: &mut Job,
    program: &Path,
) -> Result<Outcome> {
    let (windows, entry) = entry(app).ok_or_else(|| Error::NotInstalled(app.name.clone()))?;
    if process::running_in(&entry.folder).len() > 1 {
        return Err(Error::Failed(
            "Another Stoa program is open. Close it and try again.".into(),
        ));
    }
    let (folder, setup, locked) = get_setup(paths, fetch, windows, job)?;
    (job.progress)(Step::Installing);
    let log = new_log(paths, &app.id)?;
    let mut arguments = setup_arguments(entry.scope, &log);
    let window = entry.folder.join(&windows.setup.exe);
    if program.file_name() == window.file_name() {
        arguments.push_str(&format!(" /REOPEN=\"{}\"", window.display()));
    }
    process::start(&setup, &arguments)?;
    drop(locked);
    folder.keep();
    Ok(Outcome {
        reopened: false,
        is_finishing: true,
    })
}

pub fn start_updated(_: &Path, _: &str) -> Result<()> {
    Ok(())
}

pub fn is_running(_: &Paths, app: &App) -> bool {
    entry(app).is_some_and(|(_, entry)| !process::running_in(&entry.folder).is_empty())
}

pub fn can_close(_: &Paths, app: &App) -> bool {
    entry(app).is_some_and(|(windows, entry)| quit_command(windows, &entry).is_some())
}

pub fn open(program: &Path) -> Result<()> {
    if !is_program(program) {
        return Err(Error::Failed(format!(
            "{} is missing. Install the latest version first.",
            program.display()
        )));
    }
    process::start(program, "").map(drop)
}

pub fn show(target: &OsStr) -> Result<()> {
    process::start(Path::new(target), "").map(drop)
}

pub fn notice(app: &App) -> Option<&Notice> {
    app.windows.as_ref()?.setup.notice.as_ref()
}

pub fn download_size(app: &App) -> Option<u64> {
    Some(app.windows.as_ref()?.download.size)
}

pub fn install(paths: &Paths, fetch: &dyn Fetch, app: &App, job: &mut Job) -> Result<Outcome> {
    let windows = app
        .windows
        .as_ref()
        .ok_or_else(|| Error::Failed(format!("{} isn't available for Windows.", app.name)))?;
    let before = Entry::find(&windows.setup.app_id);
    check_can_close(app, windows, before.as_ref(), job)?;

    let (folder, setup, locked) = get_setup(paths, fetch, windows, job)?;

    let running = match &before {
        Some(entry) => close(app, windows, entry, job)?,
        None => None,
    };
    (job.progress)(Step::Installing);
    let result = run_setup(paths, app, windows, before.as_ref(), job.choices, &setup);
    drop((locked, folder));
    let reopened = running.is_some_and(|(program, arguments)| {
        is_program(&program) && process::start(&program, &arguments).is_ok()
    });
    result?;
    Ok(Outcome {
        reopened,
        is_finishing: false,
    })
}

fn get_setup(
    paths: &Paths,
    fetch: &dyn Fetch,
    windows: &Windows,
    job: &mut Job,
) -> Result<(DownloadFolder, PathBuf, fs::File)> {
    let folder = DownloadFolder::create(paths)?;
    let setup = folder.path().join("setup.exe");
    let total = windows.download.size;
    let progress = &mut *job.progress;
    drop(download(
        fetch,
        &windows.download,
        &setup,
        &mut |done| progress(Step::Downloading { done, total }),
        job.cancel,
    )?);
    let locked = lock_and_check(&setup, &windows.download.sha256)?;
    if job.cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    Ok((folder, setup, locked))
}

fn setup_arguments(scope: Scope, log: &Path) -> String {
    format!(
        "{SILENT} /SP- /NOCLOSEAPPLICATIONS {} /LOG=\"{}\"",
        scope.flag(),
        log.display()
    )
}

pub fn uninstall(paths: &Paths, app: &App, job: &mut Job) -> Result<Vec<PathBuf>> {
    if app.is_own() {
        return Err(Error::NotOurs(format!(
            "Remove {} in the Windows settings, under Apps.",
            app.name
        )));
    }
    let (windows, entry) = entry(app).ok_or_else(|| Error::NotInstalled(app.name.clone()))?;
    if !is_program(&entry.uninstaller) {
        return Err(Error::Failed(format!(
            "The uninstaller of {} is missing. Install the latest version first.",
            app.name
        )));
    }
    check_can_close(app, windows, Some(&entry), job)?;
    close(app, windows, &entry, job)?;
    let log = new_log(paths, &app.id)?;
    let arguments = format!("{SILENT} /LOG=\"{}\"", log.display());
    let code = process::run(&entry.uninstaller, &arguments)?;
    let deadline = Instant::now() + UNINSTALL_LIMIT;
    while code == 0 && Instant::now() < deadline {
        if Entry::read(&windows.setup.app_id, entry.scope).is_none() {
            return Ok(Vec::new());
        }
        thread::sleep(POLL);
    }
    let why = format!(
        "The uninstaller of {} didn't finish (code {code}).",
        app.name
    );
    Err(Error::Installer { why, log })
}

pub fn remove_old(_: &Paths, old: &OldApp) -> Result<()> {
    Err(Error::NotInstalled(old.id.into()))
}

fn run_setup(
    paths: &Paths,
    app: &App,
    windows: &Windows,
    before: Option<&Entry>,
    choices: Option<&[String]>,
    setup: &Path,
) -> Result<()> {
    let log = new_log(paths, &app.id)?;
    let scope = before.map_or(Scope::CurrentUser, |entry| entry.scope);
    let mut arguments = setup_arguments(scope, &log);
    if before.is_none() {
        let tasks = &windows.setup.tasks;
        let picked: Vec<&str> = tasks
            .iter()
            .filter(|t| choices.map_or(t.default, |c| c.contains(&t.id)))
            .map(|t| t.id.as_str())
            .collect();
        arguments.push_str(&format!(" /TASKS=\"{}\"", picked.join(",")));
    }
    let code = process::run(setup, &arguments)?;
    if code != 0 {
        let why = format!("The installer of {} stopped with code {code}.", app.name);
        return Err(Error::Installer { why, log });
    }
    let after = Entry::read(&windows.setup.app_id, scope);
    if after.is_none_or(|entry| entry.version != app.version) {
        let why = format!(
            "The installer of {} finished, but Windows doesn't show version {}.",
            app.name, app.version
        );
        return Err(Error::Installer { why, log });
    }
    Ok(())
}

fn lock_and_check(setup: &Path, sha256: &str) -> Result<fs::File> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(setup)
        .map_err(|e| Error::io("open", setup, &e))?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).map_err(|e| Error::io("read", setup, &e))?;
    if hex(&hash.finalize()) == sha256 {
        Ok(file)
    } else {
        Err(mismatch())
    }
}

fn check_can_close(app: &App, windows: &Windows, entry: Option<&Entry>, job: &Job) -> Result<()> {
    let Some(entry) = entry.filter(|e| !process::running_in(&e.folder).is_empty()) else {
        return Ok(());
    };
    if quit_command(windows, entry).is_none() {
        return Err(Error::CannotClose(app.name.clone()));
    }
    if !job.close_running {
        return Err(Error::Running(app.name.clone()));
    }
    Ok(())
}

fn close(
    app: &App,
    windows: &Windows,
    entry: &Entry,
    job: &mut Job,
) -> Result<Option<(PathBuf, String)>> {
    check_can_close(app, windows, Some(entry), job)?;
    let running = process::running_in(&entry.folder);
    let Some((command, arguments)) = quit_command(windows, entry).filter(|_| !running.is_empty())
    else {
        return Ok(None);
    };
    (job.progress)(Step::Closing);
    let program = entry.folder.join(&windows.setup.exe);
    let reopen = running
        .iter()
        .find(|r| {
            let name = r.program.file_name().unwrap_or_default();
            name.eq_ignore_ascii_case(&windows.setup.exe)
        })
        .map(|r| (program, r.arguments()));
    drop(running);
    quit(&app.name, &command, arguments, || {
        !process::running_in(&entry.folder).is_empty()
    })?;
    Ok(reopen)
}

fn quit_command<'a>(windows: &'a Windows, entry: &Entry) -> Option<(PathBuf, &'a [String])> {
    let (command, arguments) = windows.setup.quit.split_first()?;
    let command = entry.folder.join(command);
    is_program(&command).then_some((command, arguments))
}

fn entry(app: &App) -> Option<(&Windows, Entry)> {
    let windows = app.windows.as_ref()?;
    Some((windows, Entry::find(&windows.setup.app_id)?))
}

fn is_program(path: &Path) -> bool {
    path.is_absolute() && path.is_file()
}

fn new_log(paths: &Paths, id: &str) -> Result<PathBuf> {
    let folder = paths.own_state().join("logs");
    fs::create_dir_all(&folder).map_err(|e| Error::io("create", &folder, &e))?;
    let mut old: Vec<_> = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .collect();
    old.sort();
    let extra = (old.len() + 1).saturating_sub(KEPT_LOGS);
    for (_, path) in old.into_iter().take(extra) {
        let _ = fs::remove_file(path);
    }
    Ok(folder.join(format!("{id}-{}.log", now())))
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}
