use std::{
    io::{self, Read, Write},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{Error, Result};

pub const USER_AGENT: &str = concat!("Stoa/", env!("CARGO_PKG_VERSION"));

pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()>;
}

pub fn copy(mut from: impl Read, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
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
