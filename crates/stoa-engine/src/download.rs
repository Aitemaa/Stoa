use std::{
    fs::{self, File},
    io::{self, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use sha2::{Digest, Sha256};

use crate::{Error, Fetch, Paths, Result, catalog::Download, store};

pub struct DownloadFolder(PathBuf);

impl DownloadFolder {
    pub fn create(paths: &Paths) -> Result<Self> {
        let folder = paths.downloads();
        let _ = fs::remove_dir_all(&folder);
        store::make_parent(&folder)?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        #[cfg(windows)]
        builder.recursive(true);
        builder
            .create(&folder)
            .map_err(|e| Error::io("create", &folder, &e))?;
        Ok(Self(folder))
    }

    /// Leaves the files for the program that was started from them. The next download removes them.
    #[cfg(windows)]
    pub fn keep(self) {
        std::mem::forget(self);
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for DownloadFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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
        return Err(mismatch());
    }
    file.rewind().map_err(|e| Error::io("read", to, &e))?;
    Ok(file)
}

pub fn mismatch() -> Error {
    Error::Verification("the download doesn't match the signed catalog".into())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
