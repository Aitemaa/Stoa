use std::{
    fs::{self, File},
    io::{self, Seek, Write},
    path::Path,
    sync::atomic::AtomicBool,
};

use sha2::{Digest, Sha256};

use crate::{Error, Fetch, Result, catalog::Download};

struct Checked<'a> {
    file: &'a File,
    hash: Sha256,
    done: u64,
    failed: Option<io::Error>,
    progress: &'a mut dyn FnMut(u64),
}

impl Write for Checked<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if let Err(e) = self.file.write_all(data) {
            let copy = io::Error::from(e.kind());
            self.failed = Some(e);
            return Err(copy);
        }
        self.hash.update(data);
        self.done += data.len() as u64;
        (self.progress)(self.done);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn download(
    fetch: &dyn Fetch,
    item: &Download,
    to: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<File> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(|e| Error::io("create", to, &e))?;
    let mut out = Checked {
        file: &file,
        hash: Sha256::new(),
        done: 0,
        failed: None,
        progress,
    };
    let result = fetch.get(&item.url, item.size, &mut out, cancel);
    if let Some(e) = out.failed {
        return Err(Error::io("write", to, &e));
    }
    result?;
    if out.done != item.size {
        return Err(Error::Network("the download was cut short".into()));
    }
    if hex(&out.hash.finalize()) != item.sha256 {
        return Err(Error::Verification(
            "the download doesn't match the signed catalog".into(),
        ));
    }
    file.rewind().map_err(|e| Error::io("read", to, &e))?;
    Ok(file)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
