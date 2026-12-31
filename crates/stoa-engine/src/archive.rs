use std::{
    collections::HashSet,
    io::{self, Read},
    path::Component,
};

use flate2::read::GzDecoder;

const MAX_UNPACKED: u64 = 1 << 30;

pub struct ArchiveFile {
    pub path: String,
    pub executable: bool,
    pub data: Vec<u8>,
}

pub fn read_files(
    tarball: impl Read,
    root: &str,
    wanted: &[&str],
    mut found: impl FnMut(ArchiveFile) -> Result<(), String>,
) -> Result<(), String> {
    let broken = |e: io::Error| format!("the archive is damaged ({e})");
    let mut archive = tar::Archive::new(GzDecoder::new(tarball));
    let mut seen = HashSet::new();
    let mut unpacked = 0;
    for entry in archive.entries().map_err(broken)? {
        let mut entry = entry.map_err(broken)?;
        let path = entry.path().map_err(broken)?.into_owned();
        let shown = path.display().to_string();
        let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
        let Some(inner) = path.strip_prefix(root).ok().filter(|_| plain) else {
            return Err(format!("the archive has an unsafe path, {shown}"));
        };
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            return Err(format!("the archive has a link or special file, {shown}"));
        }
        let inner = inner.to_string_lossy().into_owned();
        if !seen.insert(inner.clone()) {
            return Err(format!("the archive lists {shown} twice"));
        }
        unpacked += entry.size();
        if unpacked > MAX_UNPACKED {
            return Err("the archive is too large".into());
        }
        if wanted.contains(&inner.as_str()) {
            let mut data = Vec::new();
            entry.read_to_end(&mut data).map_err(broken)?;
            let executable = entry.header().mode().map_err(broken)? & 0o100 != 0;
            found(ArchiveFile {
                path: inner,
                executable,
                data,
            })?;
        }
    }
    match wanted.iter().find(|w| !seen.contains(**w)) {
        Some(missing) => Err(format!("the archive has no file {missing}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use tar::{Builder, EntryType, Header};

    fn tarball(entries: &[(&str, EntryType)]) -> Vec<u8> {
        let mut tar = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, kind) in entries {
            let mut header = Header::new_gnu();
            header.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
            header.set_entry_type(*kind);
            header.set_mode(0o755);
            if kind.is_symlink() || kind.is_hard_link() {
                header.set_link_name("/etc/passwd").unwrap();
            }
            header.set_size(if kind.is_file() { 2 } else { 0 });
            header.set_cksum();
            let data: &[u8] = if kind.is_file() { b"hi" } else { b"" };
            tar.append(&header, data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn read(tarball: &[u8]) -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        read_files(tarball, "app", &["klio"], |file| {
            names.push(file.path);
            Ok(())
        })?;
        Ok(names)
    }

    #[test]
    fn reads_only_what_is_wanted() {
        let tarball = tarball(&[
            ("app/", EntryType::Directory),
            ("app/klio", EntryType::Regular),
            ("app/other", EntryType::Regular),
        ]);
        assert_eq!(read(&tarball), Ok(vec!["klio".into()]));
    }

    #[test]
    fn refuses_unsafe_archives() {
        let file = EntryType::Regular;
        for (extra, kind, why) in [
            ("../klio", file, "unsafe path"),
            ("app/../../klio", file, "unsafe path"),
            ("/etc/cron.d/klio", file, "unsafe path"),
            ("elsewhere/klio", file, "unsafe path"),
            ("app/link", EntryType::Symlink, "link or special"),
            ("app/link", EntryType::Link, "link or special"),
            ("app/pipe", EntryType::Fifo, "link or special"),
            ("app/klio", file, "twice"),
        ] {
            let error = read(&tarball(&[("app/klio", file), (extra, kind)])).unwrap_err();
            assert!(error.contains(why), "{extra}: {error}");
        }
        assert!(
            read(&tarball(&[("app/other", file)]))
                .unwrap_err()
                .contains("no file klio")
        );
    }

    #[test]
    fn refuses_a_cut_off_archive() {
        let whole = tarball(&[("app/klio", EntryType::Regular)]);
        assert!(
            read(&whole[..whole.len() / 2])
                .unwrap_err()
                .contains("damaged")
        );
    }
}
