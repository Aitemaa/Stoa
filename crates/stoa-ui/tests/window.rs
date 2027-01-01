use std::{collections::HashSet, path::PathBuf};

use stoa_core::{AppState, ThemeMode};
use stoa_engine::{Error, OldApp, Removed, Step};
use stoa_ui::{
    Action, Activity, Assets, Command, Dialog, Event, Key, Kind, Look, Purpose, Screen, Target, Ui,
    Work, paint, sample,
};

const WIDE: (u32, u32) = (880, 695);
const SMALL: (u32, u32) = (560, 480);

fn view(name: &str) -> Ui {
    let mut ui = sample::view(name, ThemeMode::Dark).unwrap();
    ui.out.clear();
    draw(&mut ui, WIDE);
    ui
}

fn draw(ui: &mut Ui, (width, height): (u32, u32)) {
    let mut pixels = vec![0; (width * height * 4) as usize];
    let mut target = Target {
        pixels: &mut pixels,
        width,
        height,
        scale: 1.0,
    };
    paint(ui, &mut target, &mut Assets::load());
}

fn press(ui: &mut Ui, keys: &[Key]) -> Vec<Command> {
    for key in keys {
        ui.key(*key);
        draw(ui, WIDE);
    }
    std::mem::take(&mut ui.out)
}

fn look(id: &str, running: bool, can_close: bool) -> Look {
    Look {
        id: id.into(),
        running,
        can_close,
        user_data: Vec::new(),
    }
}

fn answer(ui: &mut Ui, purpose: Purpose, looks: Vec<Look>) -> Vec<Command> {
    ui.handle(Event::Looked(purpose, looks));
    draw(ui, WIDE);
    std::mem::take(&mut ui.out)
}

fn started(commands: &[Command]) -> Option<&Work> {
    match commands {
        [Command::Start(work)] => Some(work),
        _ => None,
    }
}

fn looks_at(commands: &[Command], purpose: Purpose) -> Vec<String> {
    match commands {
        [Command::Look(p, apps)] if *p == purpose => apps.iter().map(|a| a.id.clone()).collect(),
        other => panic!("expected a look for {purpose:?}, got {other:?}"),
    }
}

fn click(ui: &mut Ui, action: &Action) -> Vec<Command> {
    let hit = ui.hits.iter().rfind(|h| h.action == *action).unwrap().rect;
    let (x, y) = (hit.x + hit.w / 2.0, hit.y + hit.h / 2.0);
    ui.press(x, y);
    ui.release(x, y);
    draw(ui, WIDE);
    std::mem::take(&mut ui.out)
}

#[test]
fn updating_a_closed_app_needs_no_question() {
    let mut ui = view("home");
    let asked = press(&mut ui, &[Key::Update]);
    assert_eq!(looks_at(&asked, Purpose::Update), ["rhea"]);
    let commands = answer(&mut ui, Purpose::Update, vec![look("rhea", false, true)]);
    let work = started(&commands).unwrap();
    assert_eq!((work.app.id.as_str(), work.kind), ("rhea", Kind::Install));
    assert!(!work.close_running);

    let (done, total) = (5, 10);
    ui.handle(Event::Progress(Step::Downloading { done, total }));
    assert!(matches!(
        press(&mut ui, &[Key::Enter])[..],
        [Command::Cancel]
    ));
    ui.handle(Event::Progress(Step::Installing));
    assert!(press(&mut ui, &[Key::Enter]).is_empty());
    ui.handle(Event::Finished(Ok(Removed::default())));
    assert!(ui.activity.is_empty() && ui.current.is_none());
}

#[test]
fn a_running_app_is_closed_only_after_asking() {
    let mut ui = view("home");
    answer(&mut ui, Purpose::Update, vec![look("rhea", true, true)]);
    assert!(matches!(ui.dialog, Some(Dialog::Update { .. })));
    assert!(press(&mut ui, &[Key::Escape]).is_empty());
    assert!(ui.dialog.is_none() && ui.activity.is_empty());

    answer(&mut ui, Purpose::Update, vec![look("rhea", true, true)]);
    let commands = press(&mut ui, &[Key::Enter]);
    assert!(started(&commands).unwrap().close_running);
}

#[test]
fn an_app_stoa_cannot_close_is_looked_at_again() {
    let mut ui = view("home");
    answer(&mut ui, Purpose::Update, vec![look("iris", true, false)]);
    assert!(matches!(ui.dialog, Some(Dialog::CloseFirst { .. })));
    let commands = press(&mut ui, &[Key::Enter]);
    assert_eq!(looks_at(&commands, Purpose::Update), ["iris"]);
}

#[test]
fn update_all_runs_one_at_a_time_and_survives_a_failure() {
    let mut ui = view("home");
    let asked = press(&mut ui, &[Key::UpdateAll]);
    assert_eq!(looks_at(&asked, Purpose::UpdateAll), ["rhea", "iris"]);
    let looks = vec![look("rhea", true, true), look("iris", false, true)];
    answer(&mut ui, Purpose::UpdateAll, looks);
    let commands = press(&mut ui, &[Key::Enter]);
    let first = started(&commands).unwrap();
    assert_eq!((first.app.id.as_str(), first.close_running), ("rhea", true));
    assert_eq!(ui.activity["iris"], Activity::Waiting);

    ui.handle(Event::Finished(Err(Error::Network("lost".into()))));
    let commands = std::mem::take(&mut ui.out);
    assert_eq!(started(&commands).unwrap().app.id, "iris");
    assert!(matches!(ui.activity["rhea"], Activity::Failed { .. }));
    ui.handle(Event::Finished(Ok(Removed::default())));
    assert!(ui.out.is_empty() && ui.current.is_none());
    assert_eq!((ui.batch, ui.finished), (0, 0));
}

#[test]
fn apps_can_be_left_out_of_update_all() {
    let mut ui = view("home");
    let looks = vec![look("rhea", false, true), look("iris", true, false)];
    answer(&mut ui, Purpose::UpdateAll, looks);
    ui.activate(Action::Toggle(1));
    let Some(Dialog::UpdateAll(picks)) = &ui.dialog else {
        panic!("no dialog");
    };
    assert!(picks[0].on && !picks[1].on, "a blocked app can't be picked");
    press(&mut ui, &[Key::Tab, Key::Space]);
    assert!(press(&mut ui, &[Key::BackTab, Key::Tab]).is_empty());
    assert!(!ui.can_confirm());
    ui.focus = None;
    assert!(press(&mut ui, &[Key::Enter]).is_empty());
    assert!(ui.dialog.is_some(), "nothing picked, so nothing to confirm");
}

#[test]
fn waiting_apps_can_be_skipped_or_stopped() {
    let mut ui = view("progress");
    click(&mut ui, &Action::Skip("iris".into()));
    assert!(ui.queue.is_empty() && !ui.activity.contains_key("iris"));
    assert_eq!(ui.batch, 1);

    let mut ui = view("progress");
    click(&mut ui, &Action::StopAfter);
    assert!(ui.queue.is_empty() && ui.current.is_some());
    ui.handle(Event::Finished(Err(Error::Cancelled)));
    assert!(ui.activity.is_empty(), "cancelling is not a failure");
}

#[test]
fn uninstalling_works_from_the_menu_with_keys_alone() {
    let mut ui = view("home");
    while ui.focus != Some(Action::More("klio".into())) {
        press(&mut ui, &[Key::Tab]);
    }
    press(&mut ui, &[Key::Enter]);
    assert!(ui.menu.is_some());
    while ui.focus != Some(Action::Uninstall("klio".into())) {
        press(&mut ui, &[Key::Down]);
    }
    let asked = press(&mut ui, &[Key::Enter]);
    assert_eq!(looks_at(&asked, Purpose::Uninstall), ["klio"]);
    assert!(answer(&mut ui, Purpose::Uninstall, vec![look("klio", false, true)]).is_empty());
    let commands = press(&mut ui, &[Key::Enter]);
    assert_eq!(started(&commands).unwrap().kind, Kind::Uninstall);
}

#[test]
fn files_kept_after_uninstalling_are_named() {
    let mut ui = view("home");
    answer(&mut ui, Purpose::Uninstall, vec![look("klio", false, true)]);
    press(&mut ui, &[Key::Enter]);
    ui.handle(Event::Finished(Ok(Removed {
        changed_files: vec![PathBuf::from("/a/klio.desktop"), PathBuf::from("/a/b")],
        user_data: Vec::new(),
    })));
    let text = &ui.banner.as_ref().unwrap().text;
    assert!(text.contains("/a/klio.desktop and 1 more"), "{text}");
}

#[test]
fn stoa_updates_itself_last_and_then_restarts() {
    let own = Action::Update("stoa".into());
    let mut ui = view("own-update");
    assert_eq!(looks_at(&click(&mut ui, &own), Purpose::Update), ["stoa"]);
    press(&mut ui, &[Key::Update]);
    let rhea = vec![look("rhea", false, true)];
    answer(&mut ui, Purpose::Update, rhea);
    answer(&mut ui, Purpose::Update, vec![look("stoa", false, true)]);
    assert!(
        ui.hits
            .iter()
            .any(|h| h.action == Action::Skip("stoa".into()))
    );
    answer(&mut ui, Purpose::Update, vec![look("iris", false, true)]);
    let queue: Vec<&str> = ui.queue.iter().map(|w| w.app.id.as_str()).collect();
    assert_eq!(queue, ["iris", "stoa"]);

    ui.handle(Event::Finished(Ok(Removed::default())));
    ui.handle(Event::Finished(Ok(Removed::default())));
    ui.out.clear();
    assert!(answer(&mut ui, Purpose::Update, vec![look("iris", false, true)]).is_empty());
    assert!(ui.queue.is_empty());
    ui.handle(Event::Finished(Ok(Removed::default())));
    assert!(matches!(&ui.out[..], [Command::Restart(version)] if version == "99.0.0"));
}

#[test]
fn a_failed_own_update_can_be_tried_again() {
    let mut ui = view("own-update");
    answer(&mut ui, Purpose::Update, vec![look("stoa", false, true)]);
    assert!(matches!(
        click(&mut ui, &Action::Cancel)[..],
        [Command::Cancel]
    ));
    ui.handle(Event::Finished(Err(Error::Network("gone".into()))));
    draw(&mut ui, WIDE);
    let again = click(&mut ui, &Action::Update("stoa".into()));
    assert_eq!(looks_at(&again, Purpose::Update), ["stoa"]);
}

#[test]
fn a_copy_that_cannot_update_itself_says_where_to_get_the_new_one() {
    for (state, can_download) in [
        (AppState::InstalledElsewhere, true),
        (AppState::ManagedByPacman, false),
    ] {
        let mut ui = view("own-update");
        ui.own.as_mut().unwrap().found.state = state;
        draw(&mut ui, WIDE);
        let update = Action::Update("stoa".into());
        assert!(ui.hits.iter().all(|h| h.action != update));
        let link = ui.hits.iter().any(|h| matches!(h.action, Action::Link(_)));
        assert_eq!(link, can_download);
    }
}

#[test]
fn offline_hides_update_all_until_a_check_works() {
    let mut ui = view("offline");
    assert!(press(&mut ui, &[Key::UpdateAll]).is_empty());
    assert!(ui.hits.iter().all(|h| h.action != Action::UpdateAll));
    assert!(matches!(
        press(&mut ui, &[Key::Check, Key::Check])[..],
        [Command::Check]
    ));
    ui.handle(Event::Checked(Ok(())));
    draw(&mut ui, WIDE);
    assert!(ui.hits.iter().any(|h| h.action == Action::UpdateAll));
}

#[test]
fn a_second_app_waits_for_the_first() {
    let mut ui = view("progress");
    ui.queue.clear();
    ui.activity.remove("iris");
    let commands = answer(&mut ui, Purpose::Update, vec![look("iris", false, true)]);
    assert!(commands.is_empty());
    assert_eq!(ui.activity["iris"], Activity::Waiting);
}

#[test]
fn clicks_count_only_where_they_started() {
    let mut ui = view("home");
    ui.press(200.0, 110.0);
    ui.release(200.0, 200.0);
    assert_eq!(ui.screen, Screen::Home);
    click(&mut ui, &Action::Row(3));
    assert_eq!(ui.screen, Screen::App("enki".into()));
    assert!(press(&mut ui, &[Key::Escape]).is_empty());
    assert_eq!(ui.screen, Screen::Home);
    assert!(matches!(
        press(&mut ui, &[Key::Escape])[..],
        [Command::Close]
    ));
}

#[test]
fn clicking_outside_a_menu_only_closes_it() {
    let mut ui = view("home");
    click(&mut ui, &Action::More("klio".into()));
    assert!(ui.menu.is_some());
    ui.press(200.0, 500.0);
    ui.release(200.0, 500.0);
    assert!(ui.menu.is_none());
    assert_eq!(ui.screen, Screen::Home);
}

#[test]
fn old_versions_are_removed_after_asking() {
    let mut ui = view("home");
    ui.old = vec![OldApp {
        id: "kadex",
        new_id: "klio",
        files: vec![PathBuf::from("/b/kadex")],
        data: Vec::new(),
    }];
    draw(&mut ui, WIDE);
    press(&mut ui, &[Key::End, Key::Enter]);
    assert!(matches!(ui.dialog, Some(Dialog::RemoveOld(_))));
    assert!(matches!(
        press(&mut ui, &[Key::Enter])[..],
        [Command::RemoveOld(_)]
    ));
}

#[test]
fn every_button_can_be_reached_and_seen_with_tab() {
    for name in sample::VIEWS {
        let mut ui = view(name);
        draw(&mut ui, SMALL);
        let stop = |a: &Action| !matches!(a, Action::Row(_));
        let all: Vec<Action> = ui.hits.iter().map(|h| h.action.clone()).collect();
        let wanted = all.iter().filter(|a| stop(a)).count();
        assert!(wanted > 0, "{name} has no buttons");
        let mut seen = HashSet::new();
        for _ in 0..wanted {
            ui.key(Key::Tab);
            draw(&mut ui, SMALL);
            let focus = ui.focus.clone().unwrap();
            let hit = ui.hits.iter().find(|h| h.action == focus).unwrap();
            let inside = hit
                .visible
                .is_none_or(|v| hit.rect.y >= v.y - 1.0 && hit.rect.bottom() <= v.bottom() + 1.0);
            assert!(inside, "{name}: {focus:?} is focused but hidden");
            seen.insert(format!("{focus:?}"));
        }
        assert_eq!(seen.len(), wanted, "{name}");
    }
}

#[test]
fn any_size_can_be_drawn() {
    for name in sample::VIEWS {
        for size in [(1, 1), (60, 900), (900, 60), (3000, 300)] {
            draw(&mut view(name), size);
        }
    }
}
