use std::{
    io::{self, Read, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{Error, Fetch, Result};

const HTTP_ERROR: i32 = 22;
const USER_AGENT: &str = concat!("Stoa/", env!("CARGO_PKG_VERSION"));

pub struct Curl;

impl Fetch for Curl {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
        let mut child = Command::new("curl")
            .args(["-q", "--fail", "--silent", "--show-error", "--location"])
            .args([
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-redirs",
                "5",
            ])
            .args([
                "--connect-timeout",
                "10",
                "--speed-limit",
                "1",
                "--speed-time",
                "20",
            ])
            .args(["--user-agent", USER_AGENT, "--url", url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => Error::Failed(
                    "Stoa needs curl to download apps. Install curl and try again.".into(),
                ),
                _ => Error::Failed(format!("Couldn't start curl: {e}.")),
            })?;
        let copied = child
            .stdout
            .take()
            .map_or(Ok(()), |from| copy(from, max, out, cancel));
        if copied.is_err() {
            let _ = child.kill();
        }
        let output = child
            .wait_with_output()
            .map_err(|e| Error::Failed(format!("curl stopped: {e}.")))?;
        copied?;
        match output.status.code() {
            Some(0) => Ok(()),
            code => {
                let why = String::from_utf8_lossy(&output.stderr);
                let why = why.lines().next().unwrap_or("no reason given");
                let why = why.split_once(") ").map_or(why, |(_, rest)| rest);
                Err(Error::Network(if code == Some(HTTP_ERROR) {
                    format!("it answered with an error, {why}")
                } else {
                    why.to_string()
                }))
            }
        }
    }
}

fn copy(mut from: impl Read, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::Network(e.to_string())),
        };
        total += n as u64;
        if total > max {
            return Err(Error::Verification(
                "the download is larger than the signed catalog says".into(),
            ));
        }
        out.write_all(&buffer[..n])
            .map_err(|e| Error::Failed(format!("Couldn't save the download: {e}.")))?;
    }
}
