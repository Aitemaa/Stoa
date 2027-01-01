use std::{collections::HashSet, fmt};

use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use stoa_core::Version;

pub const SCHEMA: u32 = 1;
pub const SIGNATURE_HEADER: &str = "untrusted comment: Stoa Hub catalog";
pub const TRUSTED_KEYS: [&str; 2] = [
    include_str!("../../../catalog/keys/main.pub"),
    include_str!("../../../catalog/keys/backup.pub"),
];

pub const OWN_ID: &str = "stoa";
const OWNER_URL: &str = "https://github.com/Aitemaa/";
const LETTERS: u8 = 13;
const MAX_CATALOG_BYTES: usize = 1 << 20;
const MAX_DOWNLOAD_BYTES: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub schema: u32,
    pub serial: u64,
    pub generated: String,
    pub apps: Vec<App>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub letter: u8,
    pub summary: String,
    pub replaces: String,
    pub license: String,
    pub repo: String,
    pub version: String,
    pub released: String,
    pub notes: String,
    pub version_probe: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<Windows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<Linux>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Windows {
    #[serde(flatten)]
    pub download: Download,
    #[serde(flatten)]
    pub setup: WindowsSetup,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowsSetup {
    pub app_id: String,
    pub exe: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quit: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<Notice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub text: String,
    pub link: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Linux {
    #[serde(flatten)]
    pub download: Download,
    #[serde(flatten)]
    pub setup: LinuxSetup,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinuxSetup {
    pub min_glibc: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quit: Vec<String>,
    pub files: Vec<FileEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<Notice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    pub from: String,
    pub to: String,
    pub mode: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CatalogError {
    Malformed,
    BadSignature,
    NewerSchema(u32),
    Invalid(String),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("the catalog is not in the expected format"),
            Self::BadSignature => f.write_str("the catalog's signature is not valid"),
            Self::NewerSchema(n) => write!(f, "the catalog needs a newer Stoa (format {n})"),
            Self::Invalid(why) => write!(f, "the catalog has a bad entry: {why}"),
        }
    }
}

impl std::error::Error for CatalogError {}

pub fn open(bytes: &[u8]) -> Result<Catalog, CatalogError> {
    open_with(bytes, &TRUSTED_KEYS)
}

pub fn open_with(bytes: &[u8], keys: &[&str]) -> Result<Catalog, CatalogError> {
    if bytes.len() > MAX_CATALOG_BYTES {
        return Err(CatalogError::Malformed);
    }
    let (signature, json) = split(bytes).ok_or(CatalogError::Malformed)?;
    if signature.lines().next() != Some(SIGNATURE_HEADER) {
        return Err(CatalogError::BadSignature);
    }
    let signature = Signature::decode(signature).map_err(|_| CatalogError::BadSignature)?;
    let trusted = keys.iter().any(|key| {
        PublicKey::decode(key).is_ok_and(|key| key.verify(json, &signature, false).is_ok())
    });
    if !trusted {
        return Err(CatalogError::BadSignature);
    }
    parse(json)
}

pub fn parse(json: &[u8]) -> Result<Catalog, CatalogError> {
    #[derive(Deserialize)]
    struct Header {
        schema: u32,
    }
    let header: Header = serde_json::from_slice(json).map_err(|_| CatalogError::Malformed)?;
    if header.schema > SCHEMA {
        return Err(CatalogError::NewerSchema(header.schema));
    }
    let catalog: Catalog =
        serde_json::from_slice(json).map_err(|e| CatalogError::Invalid(e.to_string()))?;
    catalog.validate().map_err(CatalogError::Invalid)?;
    Ok(catalog)
}

fn split(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let end = bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(3)?
        .0;
    let signature = std::str::from_utf8(&bytes[..end]).ok()?;
    Some((signature, &bytes[end + 1..]))
}

impl Catalog {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut letters = HashSet::new();
        for app in &self.apps {
            app.validate().map_err(|why| format!("{}: {why}", app.id))?;
            if !ids.insert(&app.id) || !letters.insert(app.letter) {
                return Err(format!("{} is listed twice", app.id));
            }
        }
        Ok(())
    }
}

impl App {
    pub fn is_own(&self) -> bool {
        self.id == OWN_ID
    }

    fn validate(&self) -> Result<(), String> {
        check(
            !self.id.is_empty() && self.id.bytes().all(|b| b.is_ascii_lowercase()),
            "id",
        )?;
        check(self.letter < LETTERS, "letter")?;
        check(self.version.parse::<Version>().is_ok(), "version")?;
        let repo = self.repo.strip_prefix(OWNER_URL).unwrap_or_default();
        check(is_file_name(repo), "repo")?;
        if let Some(windows) = &self.windows {
            self.validate_download(&windows.download)?;
            windows.setup.validate()?;
        }
        if let Some(linux) = &self.linux {
            self.validate_download(&linux.download)?;
            linux.setup.validate()?;
        }
        Ok(())
    }

    fn validate_download(&self, download: &Download) -> Result<(), String> {
        let folder = format!("{}/releases/download/v{}/", self.repo, self.version);
        let file = download.url.strip_prefix(&folder).unwrap_or_default();
        check(is_file_name(file), "url")?;
        check((1..=MAX_DOWNLOAD_BYTES).contains(&download.size), "size")?;
        check(
            download.sha256.len() == 64
                && download
                    .sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "sha256",
        )
    }
}

impl WindowsSetup {
    pub fn validate(&self) -> Result<(), String> {
        let guid = self
            .app_id
            .strip_prefix('{')
            .and_then(|id| id.strip_suffix('}'))
            .unwrap_or_default();
        check(
            guid.len() == 36
                && guid
                    .bytes()
                    .all(|b| b == b'-' || b.is_ascii_digit() || b.is_ascii_uppercase()),
            "app_id",
        )?;
        check(is_file_name(&self.exe), "exe")?;
        validate_quit(&self.quit)?;
        validate_notice(self.notice.as_ref())?;
        check(
            self.tasks
                .iter()
                .all(|t| !t.id.is_empty() && t.id.bytes().all(|b| b.is_ascii_lowercase())),
            "tasks",
        )
    }
}

impl LinuxSetup {
    pub fn validate(&self) -> Result<(), String> {
        check(
            self.min_glibc
                .strip_prefix("2.")
                .is_some_and(|minor| minor.parse::<u32>().is_ok()),
            "min_glibc",
        )?;
        validate_quit(&self.quit)?;
        validate_notice(self.notice.as_ref())?;
        check(!self.files.is_empty(), "files")?;
        let mut targets = HashSet::new();
        for file in &self.files {
            check(is_relative_path(&file.from), &format!("from {}", file.from))?;
            check(
                is_relative_path(&file.to)
                    && (file.to.starts_with("bin/") || file.to.starts_with("share/"))
                    && targets.insert(&file.to),
                &format!("to {}", file.to),
            )?;
            check(matches!(file.mode.as_str(), "644" | "755"), "mode")?;
        }
        Ok(())
    }
}

fn validate_quit(quit: &[String]) -> Result<(), String> {
    check(
        quit.first().is_none_or(|program| is_file_name(program)),
        "quit",
    )
}

fn validate_notice(notice: Option<&Notice>) -> Result<(), String> {
    check(
        notice.is_none_or(|n| !n.text.is_empty() && n.link.starts_with("https://")),
        "notice",
    )
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("bad {what}"))
    }
}

fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'@'))
}

fn is_relative_path(path: &str) -> bool {
    path.split('/').all(is_file_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::KeyPair;

    fn sample() -> Catalog {
        serde_json::from_value(serde_json::json!({
            "schema": 1, "serial": 7, "generated": "2026-12-31T16:00:00Z",
            "apps": [{
                "id": "klio", "name": "Klio Pad", "letter": 0, "summary": "Notes", "replaces": "Notepad",
                "license": "MIT", "repo": "https://github.com/Aitemaa/Klio", "version": "0.1.5",
                "released": "2026-12-31", "notes": "", "version_probe": true,
                "linux": {
                    "url": "https://github.com/Aitemaa/Klio/releases/download/v0.1.5/klio.tar.gz",
                    "size": 10, "sha256": "0".repeat(64), "min_glibc": "2.34",
                    "files": [{ "from": "klio", "to": "bin/klio", "mode": "755" }]
                }
            }]
        }))
        .unwrap()
    }

    fn signed(keys: &KeyPair, json: &[u8]) -> Vec<u8> {
        let header = SIGNATURE_HEADER.strip_prefix("untrusted comment: ");
        let signature = minisign::sign(None, &keys.sk, json, Some("serial 7"), header).unwrap();
        let mut out = signature.to_string().trim_end().as_bytes().to_vec();
        out.push(b'\n');
        out.extend_from_slice(json);
        out
    }

    fn public(keys: &KeyPair) -> String {
        keys.pk.to_box().unwrap().to_string()
    }

    #[test]
    fn built_in_keys_are_valid_and_different() {
        for key in TRUSTED_KEYS {
            PublicKey::decode(key).unwrap();
        }
        assert_ne!(TRUSTED_KEYS[0], TRUSTED_KEYS[1]);
    }

    #[test]
    fn accepts_either_key_and_no_other() {
        let [main, backup, stranger] =
            std::array::from_fn(|_| KeyPair::generate_unencrypted_keypair().unwrap());
        let (main_pub, backup_pub) = (public(&main), public(&backup));
        let trusted = [main_pub.as_str(), backup_pub.as_str()];
        let json = serde_json::to_vec(&sample()).unwrap();
        assert_eq!(open_with(&signed(&main, &json), &trusted), Ok(sample()));
        assert_eq!(open_with(&signed(&backup, &json), &trusted), Ok(sample()));
        assert_eq!(
            open_with(&signed(&stranger, &json), &trusted),
            Err(CatalogError::BadSignature)
        );
    }

    #[test]
    fn rejects_every_single_bit_change() {
        let keys = KeyPair::generate_unencrypted_keypair().unwrap();
        let key = public(&keys);
        let good = signed(&keys, &serde_json::to_vec(&sample()).unwrap());
        assert!(open_with(&good, &[&key]).is_ok());
        for at in 0..good.len() {
            for bit in 0..8 {
                let mut bad = good.clone();
                bad[at] ^= 1 << bit;
                assert!(
                    matches!(
                        open_with(&bad, &[&key]),
                        Err(CatalogError::BadSignature | CatalogError::Malformed)
                    ),
                    "byte {at} bit {bit} was accepted"
                );
            }
        }
        for cut in 0..good.len() {
            assert!(open_with(&good[..cut], &[&key]).is_err());
        }
    }

    #[test]
    fn newer_format_is_reported_as_such() {
        assert_eq!(
            parse(br#"{"schema":2,"anything":[]}"#),
            Err(CatalogError::NewerSchema(2))
        );
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let mut value = serde_json::to_value(sample()).unwrap();
        value["apps"][0]["future"] = true.into();
        assert_eq!(parse(value.to_string().as_bytes()), Ok(sample()));
    }

    #[test]
    fn rejects_unsafe_entries() {
        let cases: [(&str, serde_json::Value); 14] = [
            ("/apps/0/id", "../klio".into()),
            ("/apps/0/letter", 13.into()),
            ("/apps/0/version", "latest".into()),
            ("/apps/0/repo", "https://github.com/Someone/Klio".into()),
            (
                "/apps/0/repo",
                "https://github.com/Aitemaa/../Someone/Klio".into(),
            ),
            (
                "/apps/0/linux/url",
                "https://example.com/klio.tar.gz".into(),
            ),
            (
                "/apps/0/linux/url",
                "https://github.com/Aitemaa/Klio/releases/download/v0.1.4/klio.tar.gz".into(),
            ),
            (
                "/apps/0/linux/url",
                "https://github.com/Aitemaa/Klio/releases/download/v0.1.5/../../x".into(),
            ),
            ("/apps/0/linux/size", 0.into()),
            ("/apps/0/linux/sha256", "ABC".into()),
            ("/apps/0/linux/files/0/to", "bin/../../.bashrc".into()),
            ("/apps/0/linux/files/0/to", "/etc/passwd".into()),
            ("/apps/0/linux/files/0/from", "../klio".into()),
            ("/apps/0/linux/files/0/mode", "4755".into()),
        ];
        for (path, bad) in cases {
            let mut value = serde_json::to_value(sample()).unwrap();
            *value.pointer_mut(path).unwrap() = bad.clone();
            assert!(
                matches!(
                    parse(value.to_string().as_bytes()),
                    Err(CatalogError::Invalid(_))
                ),
                "{path} = {bad} was accepted"
            );
        }
    }

    #[test]
    fn rejects_duplicate_apps() {
        let mut catalog = sample();
        catalog.apps.push(catalog.apps[0].clone());
        assert!(catalog.validate().is_err());
    }
}
