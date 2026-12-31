#![cfg(windows)]

use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use minisign::KeyPair;
use sha2::{Digest, Sha256};
use stoa_core::AppState;
use stoa_engine::{
    Engine, Error, Fetch, Job, Outcome, Paths, Result,
    catalog::{App, SIGNATURE_HEADER},
};
use tempfile::TempDir;

struct Web {
    catalog: Vec<u8>,
    setup: Vec<u8>,
}

impl Fetch for Web {
    fn get(&self, url: &str, _: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let body = if url.ends_with("catalog.v1") {
            &self.catalog
        } else {
            &self.setup
        };
        out.write_all(body)
            .map_err(|e| Error::Failed(e.to_string()))
    }
}

struct World {
    home: TempDir,
    engine: Engine,
    app: App,
}

impl World {
    fn new(setup: Vec<u8>, sha256: Option<String>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let at = |p: &str| home.path().join(p);
        let paths = Paths {
            bin: at("bin"),
            share: at("local"),
            config: at("roaming"),
            state: at("local"),
            cache: at("local"),
        };
        let hash: String = Sha256::digest(&setup)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let json = serde_json::json!({
            "schema": 1, "serial": 1, "generated": "",
            "apps": [{
                "id": "klio", "name": "Klio Pad", "letter": 0, "summary": "", "replaces": "",
                "license": "MIT", "repo": "https://github.com/Aitemaa/Klio", "version": "0.1.0",
                "released": "", "notes": "", "version_probe": true,
                "windows": {
                    "url": "https://github.com/Aitemaa/Klio/releases/download/v0.1.0/setup.exe",
                    "size": setup.len(), "sha256": sha256.unwrap_or(hash),
                    "app_id": "{00000000-0000-0000-0000-5704A0000001}", "exe": "klio.exe",
                    "tasks": [{ "id": "startup", "label": "Start", "default": true }]
                }
            }]
        })
        .to_string();
        let keys = KeyPair::generate_unencrypted_keypair().unwrap();
        let header = SIGNATURE_HEADER.strip_prefix("untrusted comment: ");
        let signature = minisign::sign(None, &keys.sk, json.as_bytes(), None, header).unwrap();
        let catalog = format!("{}\n{json}", signature.to_string().trim_end());
        let web = Web {
            catalog: catalog.replace("\r\n", "\n").into_bytes(),
            setup,
        };
        let public = keys.pk.to_box().unwrap().to_string();
        let engine = Engine::new(paths, Box::new(web), vec![public]);
        let app = engine
            .refresh(&AtomicBool::new(false))
            .unwrap()
            .apps
            .remove(0);
        Self { home, engine, app }
    }

    fn install(&self, cancel: bool) -> Result<Outcome> {
        let lock = self.engine.lock()?;
        self.engine.install(
            &lock,
            &self.app,
            &mut Job {
                close_running: false,
                choices: None,
                cancel: &AtomicBool::new(cancel),
                progress: &mut |_| {},
            },
        )
    }

    fn assert_nothing_installed(&self) {
        let state = self.engine.inspect(&self.app).unwrap().state;
        assert_eq!(state, AppState::NotInstalled);
        assert!(!self.home.path().join("local/stoa/downloads").exists());
    }
}

fn system_program(name: &str) -> Vec<u8> {
    let windows = PathBuf::from(env::var_os("SystemRoot").unwrap());
    fs::read(windows.join("System32").join(name)).unwrap()
}

#[test]
fn a_wrong_download_is_never_started() {
    let world = World::new(system_program("whoami.exe"), Some("0".repeat(64)));
    let result = world.install(false);
    assert!(matches!(result, Err(Error::Verification(_))), "{result:?}");
    world.assert_nothing_installed();
}

#[test]
fn cancelling_changes_nothing() {
    let world = World::new(system_program("whoami.exe"), None);
    assert!(matches!(world.install(true), Err(Error::Cancelled)));
    world.assert_nothing_installed();
}

#[test]
fn a_failing_installer_is_reported() {
    let world = World::new(system_program("whoami.exe"), None);
    let message = world.install(false).unwrap_err().to_string();
    assert!(message.contains("stopped with code 1"), "{message}");
    world.assert_nothing_installed();
}

#[test]
fn an_installer_that_installs_nothing_is_reported() {
    let does_nothing = fs::read(env::current_exe().unwrap()).unwrap();
    let world = World::new(does_nothing, None);
    let message = world.install(false).unwrap_err().to_string();
    assert!(message.contains("doesn't show version 0.1.0"), "{message}");
    world.assert_nothing_installed();
}

#[test]
fn a_file_that_is_not_a_program_is_reported() {
    let world = World::new(b"not a program".to_vec(), None);
    let message = world.install(false).unwrap_err().to_string();
    assert!(message.contains("Couldn't start"), "{message}");
    world.assert_nothing_installed();
}
