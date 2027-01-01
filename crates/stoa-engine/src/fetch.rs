use std::{
    io::{self, Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    thread,
    time::Duration,
};

use crate::{Error, Result};

pub const USER_AGENT: &str = concat!("Stoa/", env!("CARGO_PKG_VERSION"));
const CANCEL_CHECK: Duration = Duration::from_millis(50);

pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()>;
}

/// Opens and reads on another thread, so a stalled connection can still be cancelled.
pub fn copy<R: Read>(
    open: impl FnOnce() -> Result<R> + Send + 'static,
    max: u64,
    out: &mut dyn Write,
    cancel: &AtomicBool,
) -> Result<()> {
    let (send, parts) = mpsc::sync_channel(4);
    thread::spawn(move || {
        if let Err(e) = open().and_then(|from| read(from, &send)) {
            let _ = send.send(Err(e));
        }
    });
    let mut total = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let part: Vec<u8> = match parts.recv_timeout(CANCEL_CHECK) {
            Ok(part) => part?,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        total += part.len() as u64;
        if total > max {
            return Err(Error::Verification(
                "the download is larger than the signed catalog says".into(),
            ));
        }
        out.write_all(&part)
            .map_err(|e| Error::Failed(format!("Couldn't save the download: {e}.")))?;
    }
}

fn read(mut from: impl Read, parts: &SyncSender<Result<Vec<u8>>>) -> Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) if parts.send(Ok(buffer[..n].to_vec())).is_err() => return Ok(()),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Error::Network(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    struct Stalled;

    impl Read for Stalled {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            thread::sleep(Duration::from_secs(60));
            Ok(0)
        }
    }

    fn cancelled_after<R: Read>(open: impl FnOnce() -> Result<R> + Send + 'static) -> Duration {
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                cancel.store(true, Ordering::Relaxed);
            });
            copy(open, 10, &mut Vec::new(), &cancel)
        });
        assert!(matches!(result, Err(Error::Cancelled)));
        started.elapsed()
    }

    #[test]
    fn a_stalled_download_can_be_cancelled() {
        assert!(cancelled_after(|| Ok(Stalled)) < Duration::from_secs(5));
    }

    #[test]
    fn a_stalled_connection_can_be_cancelled() {
        let connect = || {
            thread::sleep(Duration::from_secs(60));
            Ok(Stalled)
        };
        assert!(cancelled_after(connect) < Duration::from_secs(5));
    }

    #[test]
    fn everything_read_is_written_up_to_the_limit() {
        let data = vec![7u8; 300_000];
        let (from, cancel) = (data.clone(), AtomicBool::new(false));
        let mut out = Vec::new();
        copy(
            move || Ok(io::Cursor::new(from)),
            300_000,
            &mut out,
            &cancel,
        )
        .unwrap();
        assert!(out == data);
        let short = copy(
            move || Ok(io::Cursor::new(data)),
            299_999,
            &mut out,
            &cancel,
        );
        assert!(matches!(short, Err(Error::Verification(_))));
    }

    #[test]
    fn a_failed_connection_says_why() {
        let open = || Err::<Stalled, _>(Error::Network("refused".into()));
        let result = copy(open, 10, &mut Vec::new(), &AtomicBool::new(false));
        assert!(matches!(result, Err(Error::Network(why)) if why == "refused"));
    }
}
