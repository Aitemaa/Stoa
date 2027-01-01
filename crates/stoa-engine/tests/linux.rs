#![cfg(target_os = "linux")]

use std::{
    collections::HashMap,
    env, fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use flate2::{Compression, write::GzEncoder};
use minisign::KeyPair;
use stoa_core::AppState;
use stoa_engine::{
    Engine, Error, Fetch, Job, Outcome, Paths, Removed, Result, Step,
    catalog::{App, Catalog, SIGNATURE_HEADER},
};
use tempfile::TempDir;

const CATALOG_URL: &str = "https://aitemaa.github.io/Stoa/catalog.v1";

#[derive(Clone, Default)]
struct Web(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl Web {
    fn put(&self, url: &str, body: Vec<u8>) {
        self.0.lock().unwrap().insert(url.into(), body);
    }

    fn change(&self, url: &str, change: impl FnOnce(&mut Vec<u8>)) {
        change(self.0.lock().unwrap().get_mut(url).unwrap());
    }
}

impl Fetch for Web {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
        let body = self.0.lock().unwrap().get(url).cloned();
        let body = body.ok_or_else(|| Error::Network("offline".into()))?;
        if body.len() as u64 > max {
            return Err(Error::Verification("too large".into()));
        }
        for part in body.chunks(1000) {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            out.write_all(part)
                .map_err(|e| Error::Failed(e.to_string()))?;
        }
        Ok(())
    }
}

struct World {
    home: TempDir,
    web: Web,
    keys: KeyPair,
    engine: Engine,
}

type TarEntry<'a> = (&'a str, u32, Vec<u8>);

fn tarball(root: &str, files: &[TarEntry]) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (path, mode, data) in files {
        let mut header = tar::Header::new_gnu();
        let path = format!("{root}/{path}");
        header.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_size(data.len() as u64);
        header.set_mode(*mode);
        header.set_cksum();
        tar.append(&header, &data[..]).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn script(version: &str) -> Vec<u8> {
    format!("#!/bin/sh\necho klio {version}\n").into_bytes()
}

impl World {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let at = |p: &str| home.path().join(p);
        let paths = Paths {
            bin: at("bin"),
            share: at("share"),
            config: at("config"),
            state: at("state"),
            cache: at("cache"),
        };
        let web = Web::default();
        let keys = KeyPair::generate_unencrypted_keypair().unwrap();
        let public = keys.pk.to_box().unwrap().to_string();
        let engine = Engine::new(paths, Box::new(web.clone()), vec![public]);
        Self {
            home,
            web,
            keys,
            engine,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.home.path().join(path)
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.at(path)).unwrap()
    }

    fn sign(&self, json: &[u8]) -> Vec<u8> {
        let header = SIGNATURE_HEADER.strip_prefix("untrusted comment: ");
        let signature = minisign::sign(None, &self.keys.sk, json, None, header).unwrap();
        let mut out = signature.to_string().trim_end().as_bytes().to_vec();
        out.push(b'\n');
        out.extend_from_slice(json);
        out
    }

    fn publish(
        &self,
        serial: u64,
        version: &str,
        files: &[TarEntry],
        list: &[(&str, &str)],
    ) -> App {
        self.publish_as("klio", serial, version, files, list)
    }

    fn publish_as(
        &self,
        id: &str,
        serial: u64,
        version: &str,
        files: &[TarEntry],
        list: &[(&str, &str)],
    ) -> App {
        let body = tarball(&format!("{id}-{version}-linux-x64"), files);
        let url =
            format!("https://github.com/Aitemaa/Klio/releases/download/v{version}/klio.tar.gz");
        let list: Vec<_> = list
            .iter()
            .map(|(from, to)| {
                let mode = if to.starts_with("bin/") { "755" } else { "644" };
                serde_json::json!({ "from": from, "to": to, "mode": mode })
            })
            .collect();
        let quit: &[&str] = if list.iter().any(|f| f["to"] == "bin/klioctl") {
            &["klioctl", "quit"]
        } else {
            &[]
        };
        use sha2::Digest;
        let sha256: String = sha2::Sha256::digest(&body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let json = serde_json::json!({
            "schema": 1, "serial": serial, "generated": "",
            "apps": [{
                "id": id, "name": "Klio Pad", "letter": 0, "summary": "", "replaces": "",
                "license": "MIT", "repo": "https://github.com/Aitemaa/Klio", "version": version,
                "released": "", "notes": "", "version_probe": true,
                "linux": {
                    "url": url, "size": body.len(), "sha256": sha256, "min_glibc": "2.17",
                    "quit": quit, "files": list
                }
            }]
        });
        self.web.put(&url, body);
        self.web
            .put(CATALOG_URL, self.sign(json.to_string().as_bytes()));
        self.refresh().unwrap().apps.remove(0)
    }

    fn publish_simple(&self, serial: u64, version: &str) -> App {
        let desktop = b"[Desktop Entry]\nExec=klio %F\n".to_vec();
        self.publish(
            serial,
            version,
            &[
                ("klio", 0o755, script(version)),
                ("klio.desktop", 0o644, desktop),
                ("icon.svg", 0o644, b"<svg/>".to_vec()),
            ],
            &[
                ("klio", "bin/klio"),
                ("klio.desktop", "share/applications/klio.desktop"),
                ("icon.svg", "share/icons/klio.svg"),
                ("icon.svg", "share/icons/klio.sticky.svg"),
            ],
        )
    }

    fn refresh(&self) -> Result<Catalog> {
        self.engine.refresh(&AtomicBool::new(false))
    }

    fn install(&self, app: &App, close_running: bool) -> Result<Outcome> {
        let lock = self.engine.lock()?;
        self.engine.install(
            &lock,
            app,
            &mut Job {
                close_running,
                choices: None,
                cancel: &AtomicBool::new(false),
                progress: &mut |_| {},
            },
        )
    }

    fn uninstall(&self, app: &App) -> Result<Removed> {
        let lock = self.engine.lock()?;
        self.engine.uninstall(
            &lock,
            app,
            &mut Job {
                close_running: false,
                choices: None,
                cancel: &AtomicBool::new(false),
                progress: &mut |_| {},
            },
        )
    }

    fn state(&self, app: &App) -> AppState {
        self.engine.inspect(app).unwrap().state
    }

    fn program_files(&self) -> Vec<String> {
        let mut found = Vec::new();
        for folder in ["bin", "share"] {
            walk(&self.at(folder), &mut found);
        }
        let mut found: Vec<String> = found
            .iter()
            .map(|p| {
                p.strip_prefix(self.home.path())
                    .unwrap()
                    .display()
                    .to_string()
            })
            .filter(|p| p != "share/stoa/installed.json" && !p.ends_with(".cache"))
            .collect();
        found.sort();
        found
    }
}

fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            walk(&entry.path(), found);
        } else {
            found.push(entry.path());
        }
    }
}

const ALL_FILES: [&str; 4] = [
    "bin/klio",
    "share/applications/klio.desktop",
    "share/icons/klio.sticky.svg",
    "share/icons/klio.svg",
];

#[test]
fn install_update_uninstall_keeps_user_data() {
    let world = World::new();
    let old = world.publish_simple(1, "0.1.0");
    assert_eq!(world.state(&old), AppState::NotInstalled);
    world.install(&old, false).unwrap();
    assert_eq!(world.state(&old), AppState::Current);
    assert_eq!(world.program_files(), ALL_FILES);
    let program = world.at("bin/klio");
    assert_eq!(
        program.metadata().unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        world.read("share/applications/klio.desktop"),
        format!("[Desktop Entry]\nExec={} %F\n", program.display())
    );

    fs::create_dir_all(world.at("config/klio")).unwrap();
    fs::write(world.at("config/klio/notes"), "mine").unwrap();

    let new = world.publish(
        2,
        "0.2.0",
        &[("klio", 0o755, script("0.2.0"))],
        &[("klio", "bin/klio")],
    );
    assert_eq!(world.state(&new), AppState::UpdateAvailable);
    world.install(&new, false).unwrap();
    assert_eq!(world.state(&new), AppState::Current);
    assert_eq!(world.program_files(), ["bin/klio"]);

    let removed = world.uninstall(&new).unwrap();
    assert!(removed.changed_files.is_empty());
    assert_eq!(removed.user_data, [world.at("config/klio")]);
    assert_eq!(world.program_files(), [""; 0]);
    assert_eq!(world.read("config/klio/notes"), "mine");
    assert!(matches!(world.uninstall(&new), Err(Error::NotInstalled(_))));
}

#[test]
fn bad_downloads_change_nothing() {
    let world = World::new();
    let old = world.publish_simple(1, "0.1.0");
    world.install(&old, false).unwrap();
    let new = world.publish_simple(2, "0.2.0");
    let url = new.linux.as_ref().unwrap().download.url.clone();
    let good = world.web.0.lock().unwrap()[&url].clone();

    let check = |expected: fn(&Error) -> bool| {
        let error = world.install(&new, false).unwrap_err();
        assert!(expected(&error), "{error:?}");
        assert_eq!(world.program_files(), ALL_FILES);
        assert!(world.read("bin/klio").contains("0.1.0"));
        assert_eq!(world.state(&new), AppState::UpdateAvailable);
        assert!(!world.at("cache/stoa/downloads").exists());
    };
    let last = good.len() - 1;
    world.web.change(&url, |b| b[last] ^= 1);
    check(|e| matches!(e, Error::Verification(_)));
    world.web.change(&url, |b| b.truncate(last));
    check(|e| matches!(e, Error::Network(_)));
    world.web.change(&url, |b| b.extend([0; 9]));
    check(|e| matches!(e, Error::Verification(_)));
    world.web.0.lock().unwrap().remove(&url);
    check(|e| matches!(e, Error::Network(_)));

    world.web.put(&url, good);
    world.install(&new, false).unwrap();
    assert!(world.read("bin/klio").contains("0.2.0"));
}

#[test]
fn unsafe_archive_changes_nothing() {
    let world = World::new();
    let app = world.publish(
        1,
        "0.1.0",
        &[
            ("klio", 0o755, script("0.1.0")),
            ("../../../evil", 0o644, b"x".to_vec()),
        ],
        &[("klio", "bin/klio")],
    );
    let error = world.install(&app, false).unwrap_err();
    assert!(matches!(error, Error::Verification(_)), "{error:?}");
    assert_eq!(world.program_files(), [""; 0]);
}

#[test]
fn catalog_must_be_signed_and_not_older() {
    let world = World::new();
    world.publish_simple(5, "0.1.0");
    let newest = world.web.0.lock().unwrap()[CATALOG_URL].clone();
    world.publish_simple(6, "0.2.0");

    world.web.put(CATALOG_URL, newest);
    assert!(matches!(world.refresh(), Err(Error::Verification(_))));
    world.web.put(CATALOG_URL, b"<html>".to_vec());
    assert!(matches!(world.refresh(), Err(Error::Verification(_))));
    world.web.0.lock().unwrap().clear();
    assert!(matches!(world.refresh(), Err(Error::Network(_))));
    let cached = world.engine.cached_catalog().unwrap();
    assert_eq!(
        (cached.serial, cached.apps[0].version.as_str()),
        (6, "0.2.0")
    );

    let cache = world.at("state/stoa/catalog.v1");
    let tampered = fs::read_to_string(&cache)
        .unwrap()
        .replace("0.2.0", "0.3.0");
    fs::write(&cache, tampered).unwrap();
    assert!(world.engine.cached_catalog().is_none());
}

#[test]
fn cancelling_changes_nothing() {
    let world = World::new();
    let app = world.publish_simple(1, "0.1.0");
    let lock = world.engine.lock().unwrap();
    let cancel = AtomicBool::new(false);
    let result = world.engine.install(
        &lock,
        &app,
        &mut Job {
            close_running: false,
            choices: None,
            cancel: &cancel,
            progress: &mut |step| {
                if matches!(step, Step::Downloading { .. }) {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        },
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(world.program_files(), [""; 0]);
}

#[test]
fn only_one_stoa_changes_apps_at_a_time() {
    let world = World::new();
    let app = world.publish_simple(1, "0.1.0");
    let lock = world.engine.lock().unwrap();
    assert!(matches!(world.install(&app, false), Err(Error::Busy)));
    drop(lock);
    world.install(&app, false).unwrap();
}

#[test]
fn takes_over_a_copy_installed_by_hand() {
    let world = World::new();
    let app = world.publish_simple(1, "0.2.0");
    fs::create_dir(world.at("bin")).unwrap();
    let put = |text: Vec<u8>| {
        fs::write(world.at("bin/klio"), text).unwrap();
        fs::set_permissions(world.at("bin/klio"), fs::Permissions::from_mode(0o755)).unwrap();
    };
    put(script("0.1.0"));
    assert_eq!(world.state(&app), AppState::UpdateAvailable);
    assert!(matches!(world.uninstall(&app), Err(Error::NotOurs(_))));
    put(b"#!/bin/sh\necho hello\n".to_vec());
    assert_eq!(world.state(&app), AppState::VersionUnknown);
    put(b"#!/bin/sh\nexec sleep 60\n".to_vec());
    assert_eq!(world.state(&app), AppState::VersionUnknown);
    world.install(&app, false).unwrap();
    assert_eq!(world.state(&app), AppState::Current);

    fs::write(world.at("share/icons/klio.svg"), "changed").unwrap();
    let removed = world.uninstall(&app).unwrap();
    assert_eq!(removed.changed_files, [world.at("share/icons/klio.svg")]);
    assert_eq!(world.program_files(), ["share/icons/klio.svg"]);
}

#[test]
fn an_interrupted_install_is_undone() {
    for had_old_version in [true, false] {
        let world = World::new();
        let old = world.publish_simple(1, "0.1.0");
        if had_old_version {
            world.install(&old, false).unwrap();
            fs::rename(world.at("bin/klio"), world.at("bin/.klio.stoa-old")).unwrap();
        } else {
            fs::create_dir_all(world.at("bin")).unwrap();
            fs::create_dir_all(world.at("share/icons")).unwrap();
            fs::create_dir_all(world.at("share/stoa")).unwrap();
        }
        let records = world.at("share/stoa/installed.json");
        let previous: serde_json::Value = fs::read(&records)
            .map(|b| serde_json::from_slice(&b).unwrap())
            .unwrap_or_default();
        fs::write(world.at("bin/klio"), script("0.2.0")).unwrap();
        fs::write(world.at("share/icons/.klio.svg.stoa-new"), "new").unwrap();
        fs::write(
            &records,
            r#"{"apps":{"klio":{"version":"0.2.0","files":[]}}}"#,
        )
        .unwrap();
        let pending = serde_json::json!({
            "app": "klio",
            "previous": previous["apps"]["klio"],
            "files": [
                { "target": world.at("bin/klio"), "replaces": had_old_version },
                { "target": world.at("share/icons/klio.svg"), "replaces": had_old_version },
            ]
        });
        fs::write(world.at("share/stoa/pending.json"), pending.to_string()).unwrap();

        drop(world.engine.lock().unwrap());
        if had_old_version {
            assert_eq!(world.program_files(), ALL_FILES);
            assert!(world.read("bin/klio").contains("0.1.0"));
            assert_eq!(world.state(&old), AppState::Current);
        } else {
            assert_eq!(world.program_files(), [""; 0]);
            assert_eq!(world.state(&old), AppState::NotInstalled);
        }
    }
}

const STAND_IN: [&str; 3] = ["stand_in_for_an_open_app", "--exact", "--ignored"];

#[test]
#[ignore = "started by the tests below as if it were an app"]
fn stand_in_for_an_open_app() {
    thread::sleep(Duration::from_secs(60));
}

fn start_when_ready(program: &Path) -> Child {
    let child = Command::new(program).args(STAND_IN).spawn().unwrap();
    let exe = format!("/proc/{}/exe", child.id());
    while fs::read_link(&exe).ok().as_deref() != Some(program) {
        thread::sleep(Duration::from_millis(5));
    }
    child
}

fn pids_of(program: &Path) -> Vec<u32> {
    fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter(|e| fs::read_link(e.path().join("exe")).is_ok_and(|exe| exe == program))
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect()
}

#[test]
fn a_running_app_is_closed_and_opened_again() {
    let world = World::new();
    let program = fs::read(env::current_exe().unwrap()).unwrap();
    let control = br#"#!/bin/sh
here="$(cd "$(dirname "$0")" && pwd -P)"
for p in /proc/[0-9]*; do
    [ "$(readlink "$p/exe")" = "$here/klio" ] && kill "${p#/proc/}"
done
exit 0
"#;
    let publish = |serial, version: &str| {
        world.publish(
            serial,
            version,
            &[
                ("klio", 0o755, program.clone()),
                ("klioctl", 0o755, control.to_vec()),
            ],
            &[("klio", "bin/klio"), ("klioctl", "bin/klioctl")],
        )
    };
    world.install(&publish(1, "0.1.0"), false).unwrap();
    let new = publish(2, "0.2.0");
    let program = world.at("bin/klio").canonicalize().unwrap();
    let mut child = start_when_ready(&program);
    let reaper = thread::spawn(move || child.wait());

    assert!(matches!(world.install(&new, false), Err(Error::Running(_))));
    assert_eq!(world.state(&new), AppState::UpdateAvailable);
    assert!(world.install(&new, true).unwrap().reopened);
    reaper.join().unwrap().unwrap();
    assert_eq!(world.state(&new), AppState::Current);
    thread::sleep(Duration::from_millis(100));
    let reopened = pids_of(&program);
    assert_eq!(reopened.len(), 1);
    let line = fs::read(format!("/proc/{}/cmdline", reopened[0])).unwrap();
    let line = String::from_utf8(line).unwrap();
    assert!(
        line.ends_with(&format!("\0{}\0", STAND_IN.join("\0"))),
        "{line:?}"
    );
    Command::new("kill")
        .arg(reopened[0].to_string())
        .status()
        .unwrap();
}

#[test]
fn an_app_that_cannot_be_closed_is_left_alone() {
    let world = World::new();
    let program = fs::read(env::current_exe().unwrap()).unwrap();
    let publish = |serial, version: &str| {
        let files = [("klio", 0o755, program.clone())];
        world.publish(serial, version, &files, &[("klio", "bin/klio")])
    };
    world.install(&publish(1, "0.1.0"), false).unwrap();
    let new = publish(2, "0.2.0");
    let mut child = start_when_ready(&world.at("bin/klio").canonicalize().unwrap());
    let result = world.install(&new, true);
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(matches!(result, Err(Error::CannotClose(_))));
    assert_eq!(world.state(&new), AppState::UpdateAvailable);
}

#[test]
fn old_versions_are_found_and_only_their_program_files_removed() {
    let world = World::new();
    let icons = "share/icons/hicolor/scalable/apps";
    for file in [
        "bin/kavox",
        "bin/kavoxctl",
        "share/applications/io.github.aitemaa.kavox.desktop",
        &format!("{icons}/kavox.svg"),
        &format!("{icons}/kavoxlike.svg"),
        "config/io.github.aitemaa.kavox/settings.json",
        "bin/unrelated",
    ] {
        fs::create_dir_all(world.at(file).parent().unwrap()).unwrap();
        fs::write(world.at(file), "x").unwrap();
    }
    let old = world.engine.old_apps();
    assert_eq!(old.len(), 1);
    assert_eq!((old[0].id, old[0].new_id), ("kavox", "lyra"));
    assert_eq!(old[0].data, [world.at("config/io.github.aitemaa.kavox")]);
    let lock = world.engine.lock().unwrap();
    world.engine.remove_old(&lock, &old[0]).unwrap();
    assert_eq!(
        world.program_files(),
        [
            "bin/unrelated".to_string(),
            format!("{icons}/kavoxlike.svg")
        ]
    );
    assert!(
        world
            .at("config/io.github.aitemaa.kavox/settings.json")
            .exists()
    );
}

const OWN_LIST: [(&str, &str); 2] = [("stoa", "bin/stoa"), ("stoactl", "bin/stoactl")];

fn own_world(folder: &str, started: &str) -> World {
    let mut world = World::new();
    fs::create_dir(world.at(folder)).unwrap();
    for (name, _) in OWN_LIST {
        fs::write(world.at(folder).join(name), "the old program").unwrap();
    }
    let program = world.at(folder).canonicalize().unwrap().join(started);
    world.engine = world.engine.running_from(program);
    world
}

fn publish_own(world: &World, serial: u64, version: &str) -> App {
    let files = OWN_LIST.map(|(name, _)| (name, 0o755, script(version)));
    world.publish_as("stoa", serial, version, &files, &OWN_LIST)
}

#[test]
fn stoa_updates_its_own_copy_while_it_runs() {
    for started in ["stoa", "stoactl"] {
        let world = own_world("bin", started);
        let same = publish_own(&world, 1, env!("CARGO_PKG_VERSION"));
        assert_eq!(world.state(&same), AppState::Current);
        let app = publish_own(&world, 2, "99.0.0");
        let found = world.engine.inspect(&app).unwrap();
        assert_eq!(found.state, AppState::UpdateAvailable);
        assert!(found.path.unwrap().ends_with("bin/stoa"));
        assert!(!world.engine.is_running(&app));

        world.install(&app, false).unwrap();
        for (name, _) in OWN_LIST {
            assert_eq!(
                world.read(&format!("bin/{name}")),
                "#!/bin/sh\necho klio 99.0.0\n"
            );
        }
        assert_eq!(world.program_files(), ["bin/stoa", "bin/stoactl"]);
        world.uninstall(&app).unwrap();
        assert!(world.program_files().is_empty());
    }
}

#[test]
fn a_bad_update_leaves_stoa_as_it_was() {
    let world = own_world("bin", "stoa");
    let app = publish_own(&world, 1, "99.0.0");
    world
        .web
        .change(&app.linux.as_ref().unwrap().download.url, |body| {
            body[50] ^= 1
        });
    let result = world.install(&app, false);
    assert!(matches!(result, Err(Error::Verification(_))));
    assert_eq!(world.read("bin/stoa"), "the old program");
}

#[test]
fn a_loose_copy_of_stoa_does_not_update_itself() {
    let world = own_world("unpacked", "stoa");
    let app = publish_own(&world, 1, "99.0.0");
    assert_eq!(world.state(&app), AppState::InstalledElsewhere);
    let Err(Error::NotOurs(why)) = world.install(&app, false) else {
        panic!("it was installed");
    };
    assert!(why.contains("/releases/latest"), "{why}");
    assert!(world.program_files().is_empty());
}
