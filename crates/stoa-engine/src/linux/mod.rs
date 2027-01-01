mod curl;
mod desktop;
mod files;
mod process;
mod records;

use std::{
    env,
    ffi::OsStr,
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::Ordering,
};

use stoa_core::{Installed, Owner, Version};

use crate::{
    Error, Fetch, Job, OldApp, Outcome, Paths, Result, Step,
    archive::{self, ArchiveFile},
    catalog::{App, FileEntry, Linux, Notice, Task},
    download::{DownloadFolder, download},
    process::{quiet, quit},
};

pub use files::recover;
pub use process::open;
use records::{Record, Records};

pub fn fetcher() -> Box<dyn Fetch> {
    Box::new(curl::Curl)
}

pub fn is_available(app: &App) -> bool {
    app.linux.is_some()
}

pub fn find(paths: &Paths, app: &App) -> Result<Option<(Installed, PathBuf)>> {
    let ours = program(paths, app);
    if is_program(&ours) {
        if let Some(record) = record(paths, app)?
            && record
                .files
                .iter()
                .any(|f| f.path == ours && files::looks_unchanged(f))
        {
            let installed = Installed {
                owner: Owner::Stoa,
                version: record.version.parse().ok(),
            };
            return Ok(Some((installed, ours)));
        }
        let installed = Installed {
            owner: Owner::ByHand,
            version: probe(app, &ours),
        };
        return Ok(Some((installed, ours)));
    }
    let folders = env::var_os("PATH").unwrap_or_default();
    let Some(path) = env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(&app.id))
        .find(|path| is_program(path))
    else {
        return Ok(None);
    };
    let installed = match pacman_version(&path) {
        Some(version) => Installed {
            owner: Owner::Pacman,
            version,
        },
        None => Installed {
            owner: Owner::Elsewhere,
            version: probe(app, &path),
        },
    };
    Ok(Some((installed, path)))
}

pub fn own_owner(paths: &Paths, app: &App, program: &Path) -> Result<Owner> {
    let folder = paths.bin.canonicalize().ok();
    if folder.is_some() && program.parent() == folder.as_deref() {
        return Ok(match record(paths, app)? {
            Some(_) => Owner::Stoa,
            None => Owner::ByHand,
        });
    }
    Ok(pacman_version(program).map_or(Owner::Elsewhere, |_| Owner::Pacman))
}

pub fn update_own(
    paths: &Paths,
    fetch: &dyn Fetch,
    app: &App,
    job: &mut Job,
    _: &Path,
) -> Result<Outcome> {
    install(paths, fetch, app, job)
}

pub fn start_updated(program: &Path, version: &str) -> Result<()> {
    let e = Command::new(program).args(["--updated", version]).exec();
    Err(Error::io("start", program, &e))
}

pub fn is_running(paths: &Paths, app: &App) -> bool {
    !process::running(&program(paths, app)).is_empty()
}

pub fn choices(_: &App) -> &[Task] {
    &[]
}

pub fn can_close(_: &Paths, app: &App) -> bool {
    app.linux.as_ref().is_some_and(|l| !l.setup.quit.is_empty())
}

pub fn show(target: &OsStr) -> Result<()> {
    let mut command = quiet("xdg-open");
    process::start(command.arg(target), Path::new("xdg-open"))
}

pub fn notice(app: &App) -> Option<&Notice> {
    app.linux.as_ref()?.setup.notice.as_ref()
}

pub fn download_size(app: &App) -> Option<u64> {
    Some(app.linux.as_ref()?.download.size)
}

pub fn install(paths: &Paths, fetch: &dyn Fetch, app: &App, job: &mut Job) -> Result<Outcome> {
    let linux = app
        .linux
        .as_ref()
        .ok_or_else(|| Error::Failed(format!("{} isn't available for Linux.", app.name)))?;
    check_glibc(app, linux)?;
    check_can_close(paths, app, job)?;

    let folder = DownloadFolder::create(paths)?;
    let total = linux.download.size;
    let progress = &mut *job.progress;
    let tarball = download(
        fetch,
        &linux.download,
        &folder.path().join("download"),
        &mut |done| progress(Step::Downloading { done, total }),
        job.cancel,
    )?;

    let staged = stage(paths, app, linux, tarball)?;
    if job.cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let before = close(paths, app, job)?;
    (job.progress)(Step::Installing);
    let result = staged.commit(paths, &app.id, &app.version);
    refresh_menus(paths);
    let reopened = before.is_some_and(|b| process::reopen(&program(paths, app), &b).is_ok());
    result?;
    Ok(Outcome {
        reopened,
        is_finishing: false,
    })
}

pub fn uninstall(paths: &Paths, app: &App, job: &mut Job) -> Result<Vec<PathBuf>> {
    let Some(record) = record(paths, app)? else {
        return Err(match find(paths, app)? {
            None => Error::NotInstalled(app.name.clone()),
            Some((installed, path)) => Error::NotOurs(match installed.owner {
                Owner::Pacman => {
                    format!("{} is managed by pacman. Remove it with pacman.", app.name)
                }
                _ => format!(
                    "Stoa didn't install {}, so it won't remove it. It's at {}.",
                    app.name,
                    path.display()
                ),
            }),
        });
    };
    check_can_close(paths, app, job)?;
    close(paths, app, job)?;
    let changed = files::remove_recorded(paths, &app.id, &record)?;
    refresh_menus(paths);
    Ok(changed)
}

pub fn remove_old(paths: &Paths, old: &OldApp) -> Result<()> {
    if !process::running(&paths.bin.join(old.id)).is_empty() {
        return Err(Error::CannotClose(old.id.into()));
    }
    for file in &old.files {
        files::remove(file)?;
    }
    refresh_menus(paths);
    Ok(())
}

fn stage(paths: &Paths, app: &App, linux: &Linux, tarball: fs::File) -> Result<files::Staged> {
    let entries = &linux.setup.files;
    let programs: Vec<(String, PathBuf)> = entries
        .iter()
        .filter_map(|f| Some((f.to.strip_prefix("bin/")?.to_string(), target(paths, f))))
        .collect();
    let programs: Vec<(String, &Path)> = programs
        .iter()
        .map(|(name, path)| (name.clone(), path.as_path()))
        .collect();
    let wanted: Vec<&str> = entries.iter().map(|f| f.from.as_str()).collect();
    let root = format!("{}-{}-linux-x64", app.id, app.version);
    let mut staged = files::Staged::default();
    let mut failure = None;
    let read = archive::read_files(tarball, &root, &wanted, |file: ArchiveFile| {
        for entry in entries.iter().filter(|e| e.from == file.path) {
            let mode = if entry.mode == "755" { 0o755 } else { 0o644 };
            let rewritten = entry
                .to
                .starts_with("share/applications/")
                .then(|| desktop::with_full_path(&String::from_utf8_lossy(&file.data), &programs));
            let data = rewritten.as_ref().map_or(&file.data[..], String::as_bytes);
            if let Err(e) = staged.add(target(paths, entry), mode, data) {
                failure = Some(e);
                return Err(String::new());
            }
        }
        Ok(())
    });
    match (failure, read) {
        (Some(e), _) => Err(e),
        (None, Err(why)) => Err(Error::Verification(why)),
        (None, Ok(())) => Ok(staged),
    }
}

fn check_can_close(paths: &Paths, app: &App, job: &Job) -> Result<()> {
    if app.is_own() || !is_running(paths, app) {
        return Ok(());
    }
    if !can_close(paths, app) {
        return Err(Error::CannotClose(app.name.clone()));
    }
    if !job.close_running {
        return Err(Error::Running(app.name.clone()));
    }
    Ok(())
}

fn close(paths: &Paths, app: &App, job: &mut Job) -> Result<Option<process::Running>> {
    check_can_close(paths, app, job)?;
    let program = program(paths, app);
    let mut running = process::running(&program);
    if app.is_own() || running.is_empty() {
        return Ok(None);
    }
    (job.progress)(Step::Closing);
    let command = app.linux.as_ref().map_or(&[][..], |l| &l.setup.quit);
    if let [command, arguments @ ..] = command {
        quit(&app.name, &paths.bin.join(command), arguments, || {
            !process::running(&program).is_empty()
        })?;
    }
    Ok(Some(running.remove(0)))
}

fn check_glibc(app: &App, linux: &Linux) -> Result<()> {
    let minor = |text: &str| text.trim().strip_prefix("2.")?.parse::<u32>().ok();
    let system = Command::new("getconf")
        .arg("GNU_LIBC_VERSION")
        .output()
        .ok()
        .and_then(|o| minor(String::from_utf8(o.stdout).ok()?.strip_prefix("glibc ")?));
    match (system, minor(&linux.setup.min_glibc)) {
        (Some(system), Some(needed)) if system < needed => Err(Error::Failed(format!(
            "{} needs a newer Linux version: glibc 2.{needed} or newer, and this system has 2.{system}.",
            app.name
        ))),
        _ => Ok(()),
    }
}

fn refresh_menus(paths: &Paths) {
    let applications = paths.share.join("applications");
    if applications.is_dir() {
        let _ = quiet("update-desktop-database")
            .arg("-q")
            .arg(applications)
            .status();
    }
    let icons = paths.share.join("icons/hicolor");
    if icons.is_dir() {
        let _ = quiet("gtk-update-icon-cache")
            .args(["-q", "-t", "-f"])
            .arg(icons)
            .status();
    }
}

fn pacman_version(path: &Path) -> Option<Option<Version>> {
    let ask = |flag: &str, what: &std::ffi::OsStr| {
        let output = Command::new("pacman").arg(flag).arg(what).output().ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        output.status.success().then(|| text.trim().to_string())
    };
    let package = ask("-Qoq", path.as_os_str())?;
    let version = ask("-Q", package.as_ref())
        .and_then(|line| line.split(' ').nth(1)?.split('-').next()?.parse().ok());
    Some(version)
}

fn probe(app: &App, path: &Path) -> Option<Version> {
    app.version_probe
        .then(|| process::probe_version(path))
        .flatten()
}

fn record(paths: &Paths, app: &App) -> Result<Option<Record>> {
    let mut records = Records::load(paths)?;
    Ok(records.apps.remove(&app.id))
}

fn program(paths: &Paths, app: &App) -> PathBuf {
    paths.bin.join(&app.id)
}

fn target(paths: &Paths, file: &FileEntry) -> PathBuf {
    match file.to.split_once('/') {
        Some(("bin", rest)) => paths.bin.join(rest),
        Some((_, rest)) => paths.share.join(rest),
        None => paths.share.join(&file.to),
    }
}

fn is_program(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
