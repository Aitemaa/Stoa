mod args;
mod ui;

use std::{env, process::ExitCode, sync::atomic::AtomicBool};

use args::{Command, Consent};
use stoa_core::AppState;
use stoa_engine::{
    Engine, Error, Installation, Job, Lock, OldApp,
    catalog::{App, Catalog},
};

const HELP: &str = "\
Installs, updates, opens and removes the apps of the suite.

usage: stoactl <command>

  list [--json]            installed and latest versions
  check                    look for new versions now
  install <app>            install the latest version
  update [<app>|--all]     update one app or everything
  open <app>
  uninstall <app>

  --yes                    don't ask before changing something
  --close-running          with --yes, also close running apps
  --choices <a,b|none>     what the installer sets up, on a first install on Windows
  --version, --help

apps: klio argus rhea enki lyra iris golem nabu stoa";

enum Failure {
    Engine(Error),
    NothingToDo(String),
    Usage(String),
    Partial,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Self::Engine(e)
    }
}

impl Failure {
    fn code(&self) -> u8 {
        match self {
            Self::NothingToDo(_) | Self::Engine(Error::NotInstalled(_)) => 2,
            Self::Engine(Error::Network(_)) => 3,
            Self::Engine(Error::Verification(_)) => 4,
            Self::Usage(_) => 64,
            Self::Engine(_) | Self::Partial => 1,
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = args::parse(&args)
        .map_err(|why| Failure::Usage(format!("{why}\nTry stoactl --help.")))
        .and_then(|(command, consent)| run(command, consent));
    let Err(failure) = result else {
        return ExitCode::SUCCESS;
    };
    match &failure {
        Failure::NothingToDo(message) => println!("{message}"),
        Failure::Usage(why) => eprintln!("stoactl: {why}"),
        Failure::Engine(e) => eprintln!("{e}"),
        Failure::Partial => {}
    }
    ExitCode::from(failure.code())
}

fn run(command: Command, consent: Consent) -> Result<(), Failure> {
    match command {
        Command::Help => {
            println!("{HELP}");
            return Ok(());
        }
        Command::Version => {
            println!("stoactl {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let engine = Engine::from_env()?;
    match command {
        Command::Help | Command::Version => Ok(()),
        Command::List { json } => list(&engine, json),
        Command::Check => check(&engine),
        Command::Install { app, choices } => install(&engine, &app, choices.as_deref(), consent),
        Command::Update { app: Some(app) } => update(&engine, &app, consent),
        Command::Update { app: None } => update_all(&engine, consent),
        Command::Open { app } => open(&engine, &app),
        Command::Uninstall { app } => uninstall(&engine, &app, consent),
    }
}

fn catalog(engine: &Engine) -> Result<Catalog, Error> {
    let cached = engine.cached_catalog();
    match cached {
        Some(catalog) if !engine.check_is_due() => Ok(catalog),
        cached => match (engine.refresh(&AtomicBool::new(false)), cached) {
            (Err(e @ Error::Network(_)), Some(catalog)) => {
                eprintln!("{e} Showing what was found {}.", ui::last_check(engine));
                Ok(catalog)
            }
            (result, _) => result,
        },
    }
}

fn find<'a>(catalog: &'a Catalog, id: &str) -> Result<&'a App, Failure> {
    catalog.apps.iter().find(|a| a.id == id).ok_or_else(|| {
        let known: Vec<&str> = catalog.apps.iter().map(|a| a.id.as_str()).collect();
        Failure::Usage(format!(
            "there is no app called {id}. Apps: {}",
            known.join(" ")
        ))
    })
}

fn list(engine: &Engine, json: bool) -> Result<(), Failure> {
    let catalog = catalog(engine)?;
    let rows = catalog
        .apps
        .iter()
        .map(|app| Ok((app, engine.inspect(app)?)))
        .collect::<Result<Vec<(&App, Installation)>, Error>>()?;
    let old = engine.old_apps();
    if json {
        println!("{}", ui::json(&rows, &old));
        return Ok(());
    }
    ui::table(&rows);
    for old in &old {
        println!(
            "\n{} is the old version of {}. Remove it with: stoactl uninstall {}",
            old.id, old.new_id, old.id
        );
    }
    println!("\nChecked {}.", ui::last_check(engine));
    Ok(())
}

fn check(engine: &Engine) -> Result<(), Failure> {
    let catalog = engine.refresh(&AtomicBool::new(false))?;
    let mut updates = 0;
    for app in &catalog.apps {
        let found = engine.inspect(app)?;
        let installed = found.installed.and_then(|i| i.version);
        if installed.is_some() && installed < app.version.parse().ok() {
            let note = match found.state {
                AppState::UpdateAvailable => String::new(),
                other => format!(" ({})", other.label()),
            };
            println!(
                "{} {} → {}{note}",
                app.name,
                ui::version(&found),
                app.version
            );
            updates += 1;
        }
    }
    if updates == 0 {
        println!("Everything is up to date.");
    }
    Ok(())
}

fn install(
    engine: &Engine,
    id: &str,
    wanted: Option<&str>,
    consent: Consent,
) -> Result<(), Failure> {
    let catalog = catalog(engine)?;
    let app = find(&catalog, id)?;
    let lock = engine.lock()?;
    let found = engine.inspect(app)?;
    let ours = found
        .installed
        .is_some_and(|i| i.owner == stoa_core::Owner::Stoa);
    if ours && found.state == AppState::Current {
        return Err(Failure::NothingToDo(format!(
            "{} {} is already installed.",
            app.name,
            ui::version(&found)
        )));
    }
    let choices = choose(app, found.installed.is_none(), wanted)?;
    let question = match found.state {
        AppState::NotInstalled => format!("Install {} {}?", app.name, app.version),
        _ => format!(
            "Replace {} {} with {}?",
            app.name,
            ui::version(&found),
            app.version
        ),
    };
    confirm(&question, consent)?;
    change(engine, &lock, app, choices.as_deref(), consent)?;
    if let Some(notice) = stoa_engine::notice(app).filter(|_| found.installed.is_none()) {
        println!("\n{}\n{}", notice.text, notice.link);
    }
    Ok(())
}

fn choose(app: &App, is_new: bool, wanted: Option<&str>) -> Result<Option<Vec<String>>, Failure> {
    let offered = if is_new {
        stoa_engine::choices(app)
    } else {
        &[]
    };
    let Some(wanted) = wanted else {
        ui::choices(app, offered);
        return Ok(None);
    };
    if offered.is_empty() {
        return Err(Failure::Usage(format!(
            "{} has nothing to choose here. --choices is for a first install on Windows",
            app.name
        )));
    }
    let picked: Vec<String> = match wanted {
        "none" => Vec::new(),
        list => list.split(',').map(String::from).collect(),
    };
    match picked.iter().find(|p| offered.iter().all(|t| t.id != **p)) {
        Some(unknown) => {
            let known: Vec<&str> = offered.iter().map(|t| t.id.as_str()).collect();
            Err(Failure::Usage(format!(
                "{} has no choice called {unknown}. Choices: {}",
                app.name,
                known.join(" ")
            )))
        }
        None => Ok(Some(picked)),
    }
}

fn update(engine: &Engine, id: &str, consent: Consent) -> Result<(), Failure> {
    let catalog = catalog(engine)?;
    let app = find(&catalog, id)?;
    let lock = engine.lock()?;
    let found = engine.inspect(app)?;
    match found.state {
        AppState::NotInstalled | AppState::Unavailable => {
            return Err(Error::NotInstalled(app.name.clone()).into());
        }
        AppState::Current => {
            return Err(Failure::NothingToDo(format!(
                "{} {} is up to date.",
                app.name,
                ui::version(&found)
            )));
        }
        _ => {}
    }
    confirm(
        &format!(
            "Update {} {} → {}?",
            app.name,
            ui::version(&found),
            app.version
        ),
        consent,
    )?;
    change(engine, &lock, app, None, consent)
}

fn update_all(engine: &Engine, consent: Consent) -> Result<(), Failure> {
    let catalog = catalog(engine)?;
    let lock = engine.lock()?;
    let mut updates = Vec::new();
    for app in &catalog.apps {
        let found = engine.inspect(app)?;
        if found.state == AppState::UpdateAvailable {
            println!("{} {} → {}", app.name, ui::version(&found), app.version);
            updates.push(app);
        }
    }
    updates.sort_by_key(|app| app.is_own());
    if updates.is_empty() {
        return Err(Failure::NothingToDo("Everything is up to date.".into()));
    }
    confirm(
        match updates.len() {
            1 => "Update this app?".to_string(),
            n => format!("Update these {n} apps?"),
        }
        .as_str(),
        consent,
    )?;
    let mut failed = false;
    for app in updates {
        if let Err(failure) = change(engine, &lock, app, None, consent) {
            failed = true;
            if let Failure::Engine(e) = failure {
                eprintln!("{} was not updated. {e}", app.name);
            }
        }
    }
    if failed {
        Err(Failure::Partial)
    } else {
        Ok(())
    }
}

fn change(
    engine: &Engine,
    lock: &Lock,
    app: &App,
    choices: Option<&[String]>,
    consent: Consent,
) -> Result<(), Failure> {
    let close_running = may_close(engine, app, consent)?;
    let cancel = AtomicBool::new(false);
    let mut progress = ui::Progress::new(&app.name);
    let result = engine.install(
        lock,
        app,
        &mut Job {
            close_running,
            choices,
            cancel: &cancel,
            progress: &mut |step| progress.show(step),
        },
    );
    progress.clear();
    let outcome = result?;
    if outcome.is_finishing {
        println!("{} {} is being installed.", app.name, app.version);
        return Ok(());
    }
    let reopened = if outcome.reopened {
        " and opened again"
    } else {
        ""
    };
    println!("{} {} is installed{reopened}.", app.name, app.version);
    Ok(())
}

fn may_close(engine: &Engine, app: &App, consent: Consent) -> Result<bool, Failure> {
    if !engine.is_running(app) || !engine.can_close(app) {
        return Ok(false);
    }
    if consent.close_running {
        return Ok(true);
    }
    if consent.yes {
        return Err(Error::Failed(format!(
            "{} is running. Close it, or add --close-running.",
            app.name
        ))
        .into());
    }
    let question = format!(
        "{} is running and will be closed. Unsaved work in it may be lost. Continue?",
        app.name
    );
    ask(&question)?;
    Ok(true)
}

fn confirm(question: &str, consent: Consent) -> Result<(), Failure> {
    if consent.yes { Ok(()) } else { ask(question) }
}

fn ask(question: &str) -> Result<(), Failure> {
    match ui::ask(question) {
        Some(true) => Ok(()),
        Some(false) => Err(Error::Cancelled.into()),
        None => Err(Failure::Usage(
            "there is no terminal to ask in. Add --yes to go ahead".into(),
        )),
    }
}

fn open(engine: &Engine, id: &str) -> Result<(), Failure> {
    let catalog = match engine.cached_catalog() {
        Some(catalog) => catalog,
        None => catalog(engine)?,
    };
    Ok(engine.open(find(&catalog, id)?)?)
}

fn uninstall(engine: &Engine, id: &str, consent: Consent) -> Result<(), Failure> {
    if let Some(old) = engine.old_apps().into_iter().find(|o| o.id == id) {
        return remove_old(engine, &old, consent);
    }
    let catalog = match engine.cached_catalog() {
        Some(catalog) => catalog,
        None => catalog(engine)?,
    };
    let app = find(&catalog, id)?;
    let lock = engine.lock()?;
    if engine.inspect(app)?.installed.is_none() {
        return Err(Error::NotInstalled(app.name.clone()).into());
    }
    confirm(
        &format!("Uninstall {}? Its settings and files are kept.", app.name),
        consent,
    )?;
    let close_running = may_close(engine, app, consent)?;
    let cancel = AtomicBool::new(false);
    let removed = engine.uninstall(
        &lock,
        app,
        &mut Job {
            close_running,
            choices: None,
            cancel: &cancel,
            progress: &mut |_| {},
        },
    )?;
    println!("{} is uninstalled.", app.name);
    ui::paths(
        "Kept, because they were changed after installing:",
        &removed.changed_files,
    );
    ui::paths("Your settings and files are still in:", &removed.user_data);
    Ok(())
}

fn remove_old(engine: &Engine, old: &OldApp, consent: Consent) -> Result<(), Failure> {
    let lock = engine.lock()?;
    ui::paths("This removes:", &old.files);
    ui::paths("This stays:", &old.data);
    confirm(&format!("Remove {}?", old.id), consent)?;
    engine.remove_old(&lock, old)?;
    println!("{} is removed.", old.id);
    Ok(())
}
