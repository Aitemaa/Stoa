//! Signs a catalog with a throwaway key, for trying Stoa's own update:
//! test-catalog <folder with the new setup and tarball>
use std::{env, error::Error, fs, path::Path};

use minisign::KeyPair;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stoa_engine::catalog::{OWN_ID, SIGNATURE_HEADER, parse};

const SUITE: &str = include_str!("../../../catalog/suite.json");
const ENDINGS: [(&str, &str); 2] = [
    ("windows", "windows-x64-setup.exe"),
    ("linux", "linux-x64.tar.gz"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let folder = env::args().nth(1).ok_or("which folder?")?;
    let folder = Path::new(&folder);
    let mut files = Vec::new();
    for file in fs::read_dir(folder)? {
        files.push(
            file?
                .file_name()
                .into_string()
                .map_err(|_| "odd file name")?,
        );
    }
    let mut suite: Value = serde_json::from_str(SUITE)?;
    let apps = suite["apps"].as_array_mut().ok_or("no apps")?;
    for app in apps.iter_mut() {
        app["version"] = "0.0.1".into();
        app["released"] = "2027-01-01".into();
        app["notes"] = "".into();
        let is_own = app["id"] == OWN_ID;
        let repo = app["repo"].as_str().ok_or("no repo")?.to_string();
        for (system, ending) in ENDINGS {
            let file = files.iter().find(|f| is_own && f.ends_with(ending));
            let Some(file) = file else {
                if is_own {
                    app[system] = Value::Null;
                } else {
                    app[system]["url"] = format!("{repo}/releases/download/v0.0.1/none").into();
                    app[system]["size"] = 1.into();
                    app[system]["sha256"] = "0".repeat(64).into();
                }
                continue;
            };
            let version = file.split('-').nth(1).ok_or("no version")?;
            let data = fs::read(folder.join(file))?;
            let hash = Sha256::digest(&data);
            app["version"] = version.into();
            app[system]["url"] = format!("{repo}/releases/download/v{version}/{file}").into();
            app[system]["size"] = data.len().into();
            app[system]["sha256"] = hash
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                .into();
        }
    }
    let catalog = json!({ "schema": 1, "serial": 1, "generated": "now", "apps": suite["apps"] });
    let catalog = serde_json::to_vec(&catalog)?;
    parse(&catalog)?;

    let keys = KeyPair::generate_unencrypted_keypair()?;
    let header = SIGNATURE_HEADER.strip_prefix("untrusted comment: ");
    let signature = minisign::sign(None, &keys.sk, &catalog[..], None, header)?.to_string();
    let signed = [signature.trim_end().as_bytes(), b"\n", &catalog].concat();
    fs::write(folder.join("catalog.v1"), signed)?;
    fs::write(folder.join("key.pub"), keys.pk.to_box()?.to_string())?;
    Ok(())
}
