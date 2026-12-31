use std::{
    ffi::OsString,
    fs,
    io::Read,
    os::unix::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use stoa_core::Version;

use crate::{Error, Result};

const PROBE_LIMIT: Duration = Duration::from_secs(2);
const QUIT_LIMIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);

pub struct Running {
    pid: u32,
    arguments: Vec<OsString>,
    folder: Option<PathBuf>,
}

pub fn running(program: &Path) -> Vec<Running> {
    let Ok(program) = program.canonicalize() else {
        return Vec::new();
    };
    let mut deleted = program.clone().into_os_string();
    deleted.push(" (deleted)");
    let mut found: Vec<Running> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            let exe = fs::read_link(entry.path().join("exe")).ok()?;
            if exe != program && exe.as_os_str() != deleted {
                return None;
            }
            let line = fs::read(entry.path().join("cmdline")).ok()?;
            let line = line.strip_suffix(b"\0").unwrap_or(&line);
            Some(Running {
                pid,
                arguments: line
                    .split(|b| *b == 0)
                    .skip(1)
                    .map(|a| OsString::from_vec(a.to_vec()))
                    .collect(),
                folder: fs::read_link(entry.path().join("cwd")).ok(),
            })
        })
        .collect();
    found.sort_by_key(|r| r.pid);
    found
}

pub fn quit(name: &str, program: &Path, command: &Path, arguments: &[String]) -> Result<()> {
    let stuck = || Error::Failed(format!("{name} didn't close. Close it and try again."));
    let deadline = Instant::now() + QUIT_LIMIT;
    let mut child = quiet(command)
        .args(arguments)
        .spawn()
        .map_err(|e| Error::io("run", command, &e))?;
    loop {
        let finished = child.try_wait().is_ok_and(|status| status.is_some());
        if finished && running(program).is_empty() {
            return Ok(());
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(stuck());
        }
        thread::sleep(POLL);
    }
}

pub fn reopen(program: &Path, before: &Running) -> Result<()> {
    let mut command = quiet(program);
    command.args(&before.arguments);
    if let Some(folder) = before.folder.as_ref().filter(|f| f.is_dir()) {
        command.current_dir(folder);
    }
    start(command, program)
}

pub fn open(program: &Path) -> Result<()> {
    start(quiet(program), program)
}

fn start(mut command: Command, program: &Path) -> Result<()> {
    command
        .process_group(0)
        .spawn()
        .map(drop)
        .map_err(|e| Error::io("open", program, &e))
}

pub fn probe_version(program: &Path) -> Option<Version> {
    let mut child = quiet(program)
        .arg("--version")
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + PROBE_LIMIT;
    while child.try_wait().ok()?.is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(POLL);
    }
    let mut text = String::new();
    child.stdout?.take(4096).read_to_string(&mut text).ok()?;
    Version::find_in(&text)
}

pub fn quiet(program: impl AsRef<Path>) -> Command {
    let mut command = Command::new(program.as_ref());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}
