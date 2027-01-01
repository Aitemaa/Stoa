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

use crate::{Error, Result, process::quiet};

const PROBE_POLL: Duration = Duration::from_millis(1);
const PROBE_LIMIT: Duration = Duration::from_secs(2);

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

pub fn reopen(program: &Path, before: &Running) -> Result<()> {
    let mut command = quiet(program);
    command.args(&before.arguments);
    if let Some(folder) = before.folder.as_ref().filter(|f| f.is_dir()) {
        command.current_dir(folder);
    }
    start(&mut command, program)
}

pub fn open(program: &Path) -> Result<()> {
    start(&mut quiet(program), program)
}

pub fn start(command: &mut Command, program: &Path) -> Result<()> {
    let mut child = command
        .process_group(0)
        .spawn()
        .map_err(|e| Error::io("open", program, &e))?;
    thread::spawn(move || child.wait());
    Ok(())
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
        thread::sleep(PROBE_POLL);
    }
    let mut text = String::new();
    child.stdout?.take(4096).read_to_string(&mut text).ok()?;
    Version::find_in(&text)
}
