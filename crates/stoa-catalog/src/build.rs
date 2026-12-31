use std::{collections::HashMap, fs, path::Path};

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use stoa_engine::catalog::{
    App, Catalog, Download, Linux, LinuxSetup, SCHEMA, Windows, WindowsSetup,
};

use crate::{Result, notes};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    apps: Vec<SuiteApp>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SuiteApp {
    id: String,
    name: String,
    letter: u8,
    summary: String,
    replaces: String,
    license: String,
    repo: String,
    version_probe: bool,
    windows: Option<WindowsSetup>,
    linux: Option<LinuxSetup>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

pub fn build(suite: Suite, releases: &Path, serial: u64, generated: &str) -> Result<Catalog> {
    let mut apps = suite
        .apps
        .into_iter()
        .map(|app| {
            let id = app.id.clone();
            build_app(app, &releases.join(&id)).map_err(|e| format!("{id}: {e}").into())
        })
        .collect::<Result<Vec<App>>>()?;
    apps.sort_by_key(|app| app.letter);
    Ok(Catalog {
        schema: SCHEMA,
        serial,
        generated: generated.to_string(),
        apps,
    })
}

fn build_app(app: SuiteApp, dir: &Path) -> Result<App> {
    let release: Release = serde_json::from_slice(&fs::read(dir.join("release.json"))?)?;
    if release.draft || release.prerelease {
        return Err("the release is a draft or a pre-release".into());
    }
    let version = release
        .tag_name
        .strip_prefix('v')
        .ok_or("the tag does not start with v")?;
    let windows = app
        .windows
        .map(|setup| -> Result<Windows> {
            let name = format!("{}-{version}-windows-x64-setup.exe", app.id);
            Ok(Windows {
                download: download(&release, dir, &name)?,
                setup,
            })
        })
        .transpose()?;
    let linux = app
        .linux
        .map(|setup| -> Result<Linux> {
            let name = format!("{}-{version}-linux-x64.tar.gz", app.id);
            let download = download(&release, dir, &name)?;
            let root = format!("{}-{version}-linux-x64/", app.id);
            check_files(&fs::read(dir.join(&name))?, &root, &setup)?;
            Ok(Linux { download, setup })
        })
        .transpose()?;
    Ok(App {
        id: app.id,
        name: app.name,
        letter: app.letter,
        summary: app.summary,
        replaces: app.replaces,
        license: app.license,
        repo: app.repo,
        version: version.to_string(),
        released: release.published_at.chars().take(10).collect(),
        notes: notes::to_plain_text(release.body.as_deref().unwrap_or_default()),
        version_probe: app.version_probe,
        windows,
        linux,
    })
}

fn download(release: &Release, dir: &Path, name: &str) -> Result<Download> {
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| format!("the release has no {name}"))?;
    let bytes = fs::read(dir.join(name))?;
    let sha256: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.len() as u64 != asset.size {
        return Err(format!("{name} has the wrong size").into());
    }
    if asset.digest.as_deref() != Some(&format!("sha256:{sha256}")) {
        return Err(format!("{name} does not match GitHub's checksum").into());
    }
    Ok(Download {
        url: asset.browser_download_url.clone(),
        size: asset.size,
        sha256,
    })
}

fn check_files(tarball: &[u8], root: &str, setup: &LinuxSetup) -> Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(tarball));
    let mut modes = HashMap::new();
    for entry in archive.entries()? {
        let entry = entry?;
        let path = entry.path()?.to_string_lossy().into_owned();
        let Some(inner) = path.strip_prefix(root) else {
            return Err(format!("{path} is outside {root}").into());
        };
        if entry.header().entry_type().is_file()
            && modes
                .insert(inner.to_string(), entry.header().mode()?)
                .is_some()
        {
            return Err(format!("{path} is in the tarball twice").into());
        }
    }
    for file in &setup.files {
        let mode = modes
            .get(&file.from)
            .ok_or_else(|| format!("the tarball has no file {}", file.from))?;
        if file.mode == "755" && mode & 0o100 == 0 {
            return Err(format!("{} is not executable", file.from).into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    fn tarball(files: &[(&str, u32)]) -> Vec<u8> {
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, mode) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(2);
            header.set_mode(*mode);
            tar.append_data(&mut header, path, &b"hi"[..]).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn setup() -> LinuxSetup {
        serde_json::from_str(
            r#"{"min_glibc":"2.34","files":[{"from":"klio","to":"bin/klio","mode":"755"}]}"#,
        )
        .unwrap()
    }

    fn error(files: &[(&str, u32)]) -> String {
        check_files(&tarball(files), "k/", &setup())
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn checks_the_tarball_has_what_the_catalog_lists() {
        assert!(check_files(&tarball(&[("k/klio", 0o755)]), "k/", &setup()).is_ok());
        assert!(error(&[("k/other", 0o755)]).contains("no file klio"));
        assert!(error(&[("k/klio", 0o644)]).contains("not executable"));
        assert!(error(&[("klio", 0o755)]).contains("outside"));
        assert!(error(&[("k/klio", 0o755), ("k/klio", 0o755)]).contains("twice"));
    }
}
