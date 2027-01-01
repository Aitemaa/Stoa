use std::path::PathBuf;

use serde_json::{Value, json};
use stoa_core::{AppState, Installed, Owner, ThemeMode};
use stoa_engine::{Error, Installation, OldApp, catalog::App};

use crate::state::{Action, Activity, Event, Kind, Local, Look, Purpose, Row, Screen, Ui, Work};

const SUITE: &str = include_str!("../../../catalog/suite.json");
const NOW: u64 = 1_798_736_400;

struct Release {
    id: &'static str,
    version: &'static str,
    installed: Option<&'static str>,
    windows: u64,
    linux: u64,
}

const fn release(
    id: &'static str,
    version: &'static str,
    installed: Option<&'static str>,
    windows: u64,
    linux: u64,
) -> Release {
    Release {
        id,
        version,
        installed,
        windows,
        linux,
    }
}

const RELEASES: [Release; 9] = [
    release("klio", "0.1.5", Some("0.1.5"), 2_100_000, 267_000),
    release("argus", "0.1.6", Some("0.1.6"), 2_600_000, 826_000),
    release("rhea", "0.3.1", Some("0.3.0"), 3_000_000, 810_000),
    release("enki", "1.0.1", Some("1.0.1"), 4_500_000, 3_000_000),
    release("lyra", "0.1.7", None, 5_400_000, 6_500_000),
    release("iris", "0.2.5", Some("0.2.4"), 2_800_000, 1_300_000),
    release("golem", "0.3.1", None, 2_800_000, 634_000),
    release("nabu", "0.1.0", None, 3_093_000, 1_949_000),
    release("stoa", "99.0.0", Some("0.1.0"), 1_600_000, 1_200_000),
];

const NOTES: &str = "\
Fixed
- The Linux download now starts on Debian 12, Ubuntu 24.04 and newer. The previous download only ran on very recent distros.
- The install script in the Linux download now works.

The app itself is unchanged since 0.3.0.";

fn rows(all_new: bool) -> Vec<Row> {
    let suite: Value = serde_json::from_str(SUITE).expect("built-in list");
    let apps = suite["apps"].as_array().expect("built-in list");
    RELEASES
        .iter()
        .filter_map(|release| {
            let app = apps.iter().find(|a| a["id"] == release.id)?;
            Some(row(app.clone(), release, all_new))
        })
        .collect()
}

fn apps(all_new: bool) -> Vec<Row> {
    let mut rows = rows(all_new);
    rows.retain(|r| !r.app.is_own());
    rows
}

fn row(mut app: Value, release: &Release, all_new: bool) -> Row {
    app["version"] = release.version.into();
    app["released"] = "2026-12-31".into();
    app["notes"] = NOTES.into();
    for (system, size) in [("windows", release.windows), ("linux", release.linux)] {
        app[system]["url"] = "https://github.com/Aitemaa/".into();
        app[system]["size"] = size.into();
        app[system]["sha256"] = json!("");
    }
    let app: App = serde_json::from_value(app).expect("built-in list");
    let installed = release.installed.filter(|_| !all_new).map(|v| Installed {
        owner: Owner::Stoa,
        version: v.parse().ok(),
    });
    let latest = release.version.parse().expect("built-in list");
    let found = Installation {
        installed,
        path: None,
        state: AppState::of(installed, latest, true),
    };
    Row { app, found }
}

pub const VIEWS: [&str; 11] = [
    "home",
    "app",
    "progress",
    "first-run",
    "states",
    "update-all",
    "uninstall",
    "install",
    "offline",
    "own-update",
    "help",
];

pub fn view(name: &str, theme: ThemeMode) -> Option<Ui> {
    let look = |id: &str, running| Look {
        id: id.into(),
        running,
        can_close: true,
        user_data: vec![PathBuf::from("/usr/local/share").join(id)],
    };
    let after = |mut ui: Ui, event| {
        ui.handle(event);
        Some(ui)
    };
    match name {
        "home" => Some(home(theme)),
        "app" => Some(app_page(theme)),
        "progress" => Some(progress(theme)),
        "first-run" => Some(first_run(theme)),
        "states" => Some(every_state(theme)),
        "update-all" => {
            let looks = vec![look("rhea", true), look("iris", false)];
            after(home(theme), Event::Looked(Purpose::UpdateAll, looks))
        }
        "uninstall" => {
            let looks = vec![look("klio", true)];
            after(home(theme), Event::Looked(Purpose::Uninstall, looks))
        }
        "install" => {
            let mut ui = first_run(theme);
            ui.activate(Action::Install("golem".into()));
            Some(ui)
        }
        "offline" => {
            let lost = Error::Network(String::new());
            after(home(theme), Event::Checked(Err(lost)))
        }
        "own-update" => {
            let mut ui = home(theme);
            ui.own = rows(false)
                .into_iter()
                .find(|r| r.app.is_own())
                .map(Box::new);
            Some(ui)
        }
        "help" => {
            let mut ui = home(theme);
            ui.activate(Action::Help);
            Some(ui)
        }
        _ => None,
    }
}

fn home(theme: ThemeMode) -> Ui {
    let mut ui = Ui::new(theme, NOW);
    ui.handle(Event::Local(Local {
        rows: apps(false),
        own: None,
        old: Vec::new(),
        last_check: Some(NOW - 130),
        auto_check: true,
    }));
    ui.selected = 2;
    ui
}

fn first_run(theme: ThemeMode) -> Ui {
    let mut ui = home(theme);
    ui.rows = apps(true);
    ui.last_check = Some(NOW);
    ui.selected = 0;
    ui
}

fn app_page(theme: ThemeMode) -> Ui {
    let mut ui = home(theme);
    ui.screen = Screen::App("rhea".into());
    ui
}

fn progress(theme: ThemeMode) -> Ui {
    let mut ui = home(theme);
    let work = |ui: &Ui, id: &str| Work {
        app: ui.row(id).expect("built-in list").app.clone(),
        kind: Kind::Install,
        close_running: false,
        choices: None,
    };
    let (now, next) = (work(&ui, "rhea"), work(&ui, "iris"));
    ui.current = Some(now);
    ui.queue.push_back(next);
    ui.batch = 2;
    let (done, total) = (502_000, 810_000);
    let activity = Activity::Downloading { done, total };
    ui.activity.insert("rhea".into(), activity);
    ui.activity.insert("iris".into(), Activity::Waiting);
    ui
}

fn every_state(theme: ThemeMode) -> Ui {
    let mut ui = home(theme);
    ui.activity.insert("klio".into(), Activity::Installing);
    ui.activity.insert(
        "iris".into(),
        Activity::Failed {
            kind: Kind::Install,
            why: "Stopped for safety: the download doesn't match the signed catalog. Nothing was changed.".into(),
            log: None,
        },
    );
    for (id, owner, version, state) in [
        ("argus", Owner::Pacman, "0.1.6", AppState::ManagedByPacman),
        ("enki", Owner::ByHand, "", AppState::VersionUnknown),
        (
            "golem",
            Owner::Elsewhere,
            "0.3.1",
            AppState::InstalledElsewhere,
        ),
    ] {
        let version = version.parse().ok();
        let row = ui.rows.iter_mut().find(|r| r.app.id == id);
        let found = &mut row.expect("built-in list").found;
        found.installed = Some(Installed { owner, version });
        found.state = state;
    }
    ui.old = vec![OldApp {
        id: "kadex",
        new_id: "klio",
        files: vec![PathBuf::from("/usr/local/bin/kadex")],
        data: vec![PathBuf::from("/usr/local/share/kadex")],
    }];
    ui
}
