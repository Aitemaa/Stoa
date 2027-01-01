use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
};

use stoa_core::{AppState, Owner, ThemeMode, ago};
use stoa_engine::{Error, Installation, OldApp, Removed, Step, catalog::App};

use crate::canvas::Rect;

#[derive(Clone, Debug)]
pub struct Row {
    pub app: App,
    pub found: Installation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Install,
    Uninstall,
}

#[derive(Clone, Debug)]
pub struct Work {
    pub app: App,
    pub kind: Kind,
    pub close_running: bool,
    pub choices: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Update,
    UpdateAll,
    Uninstall,
}

#[derive(Clone, Debug)]
pub struct Look {
    pub id: String,
    pub running: bool,
    pub can_close: bool,
    pub user_data: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum Command {
    Check,
    Look(Purpose, Vec<App>),
    Start(Box<Work>),
    Cancel,
    Open(Box<App>),
    OpenLink(String),
    OpenLog(PathBuf),
    RemoveOld(OldApp),
    SetAutoCheck(bool),
    Restart(String),
    Close,
}

#[derive(Debug)]
pub struct Local {
    pub rows: Vec<Row>,
    pub own: Option<Box<Row>>,
    pub old: Vec<OldApp>,
    pub last_check: Option<u64>,
    pub auto_check: bool,
}

#[derive(Debug)]
pub enum Event {
    Local(Local),
    Checking,
    Checked(Result<(), Error>),
    Looked(Purpose, Vec<Look>),
    Progress(Step),
    Finished(Result<Removed, Error>),
    Problem(Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Activity {
    Waiting,
    Starting,
    Downloading {
        done: u64,
        total: u64,
    },
    Closing,
    Installing,
    Removing,
    Failed {
        kind: Kind,
        why: String,
        log: Option<PathBuf>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    App(String),
}

#[derive(Clone, Debug)]
pub struct Pick {
    pub id: String,
    pub on: bool,
    pub running: bool,
    pub can_close: bool,
}

impl Pick {
    pub fn is_blocked(&self) -> bool {
        self.running && !self.can_close
    }
}

#[derive(Clone, Debug)]
pub enum Dialog {
    Install { id: String, picked: Vec<bool> },
    Update { id: String },
    UpdateAll(Vec<Pick>),
    Uninstall(Look),
    RemoveOld(OldApp),
    CloseFirst { id: String, purpose: Purpose },
    Help,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub id: String,
    pub anchor: Rect,
}

#[derive(Clone, Debug)]
pub struct Banner {
    pub text: String,
    pub can_retry: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Row(usize),
    More(String),
    Details(String),
    Open(String),
    Install(String),
    Update(String),
    Uninstall(String),
    Log(String),
    RemoveOld(usize),
    Skip(String),
    Cancel,
    StopAfter,
    Check,
    Retry,
    UpdateAll,
    Help,
    Back,
    Link(String),
    Toggle(usize),
    ToggleAutoCheck,
    Confirm,
    Dismiss,
    CloseBanner,
    Close,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub visible: Option<Rect>,
    pub action: Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Space,
    Tab,
    BackTab,
    Escape,
    Update,
    UpdateAll,
    Check,
    Help,
}

pub struct Ui {
    pub theme: ThemeMode,
    pub now: u64,
    pub rows: Vec<Row>,
    pub own: Option<Box<Row>>,
    pub old: Vec<OldApp>,
    pub last_check: Option<u64>,
    pub auto_check: bool,
    pub loaded: bool,
    pub has_close_button: bool,
    pub checking: bool,
    pub screen: Screen,
    pub selected: usize,
    pub scroll: f32,
    pub dialog_scroll: f32,
    pub dialog: Option<Dialog>,
    pub menu: Option<Menu>,
    pub banner: Option<Banner>,
    pub activity: HashMap<String, Activity>,
    pub current: Option<Work>,
    pub queue: VecDeque<Work>,
    pub batch: usize,
    pub finished: usize,
    pub hits: Vec<Hit>,
    pub hover: Option<Action>,
    pub pressed: Option<Action>,
    pub focus: Option<Action>,
    pub reveal: bool,
    pub max_scroll: f32,
    pub max_dialog_scroll: f32,
    pub page: f32,
    pub out: Vec<Command>,
}

impl Ui {
    pub fn new(theme: ThemeMode, now: u64) -> Self {
        Self {
            theme,
            now,
            rows: Vec::new(),
            own: None,
            old: Vec::new(),
            last_check: None,
            auto_check: true,
            loaded: false,
            has_close_button: false,
            checking: false,
            screen: Screen::Home,
            selected: 0,
            scroll: 0.0,
            dialog_scroll: 0.0,
            dialog: None,
            menu: None,
            banner: None,
            activity: HashMap::new(),
            current: None,
            queue: VecDeque::new(),
            batch: 0,
            finished: 0,
            hits: Vec::new(),
            hover: None,
            pressed: None,
            focus: None,
            reveal: false,
            max_scroll: 0.0,
            max_dialog_scroll: 0.0,
            page: 0.0,
            out: Vec::new(),
        }
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows
            .iter()
            .chain(self.own.as_deref())
            .find(|r| r.app.id == id)
    }

    pub fn own_update(&self) -> Option<&Row> {
        self.own.as_deref().filter(|own| {
            let installed = own.found.installed.and_then(|i| i.version);
            installed < own.app.version.parse().ok()
        })
    }

    fn is_updating_own(&self) -> bool {
        self.current.as_ref().is_some_and(|w| w.app.is_own())
    }

    pub fn updates(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| {
            r.found.state == AppState::UpdateAvailable
                && self
                    .activity
                    .get(&r.app.id)
                    .is_none_or(|a| matches!(a, Activity::Failed { .. }))
        })
    }

    pub fn is_offline(&self) -> bool {
        self.banner.as_ref().is_some_and(|b| b.can_retry)
    }

    pub fn checked(&self) -> String {
        match self.last_check {
            _ if self.checking => "Checking for updates…".into(),
            Some(at) => format!("Checked {}", ago(self.now.saturating_sub(at))),
            None => "Not checked yet".into(),
        }
    }

    pub fn tick(&mut self, now: u64) -> bool {
        let before = self.checked();
        self.now = now;
        before != self.checked()
    }

    pub fn main_action(&self, row: &Row) -> Option<Action> {
        let id = row.app.id.clone();
        match self.activity.get(&id) {
            Some(Activity::Waiting) => return Some(Action::Skip(id)),
            Some(Activity::Downloading { .. } | Activity::Starting) => {
                return Some(Action::Cancel);
            }
            Some(Activity::Closing | Activity::Installing | Activity::Removing) => return None,
            Some(Activity::Failed {
                kind: Kind::Uninstall,
                ..
            }) => return Some(Action::Uninstall(id)),
            Some(Activity::Failed { .. }) => {
                return Some(match row.found.state {
                    AppState::NotInstalled => Action::Install(id),
                    _ => Action::Update(id),
                });
            }
            None => {}
        }
        match row.found.state {
            AppState::Unavailable => None,
            AppState::NotInstalled => Some(Action::Install(id)),
            AppState::UpdateAvailable => Some(Action::Update(id)),
            _ => Some(Action::Open(id)),
        }
    }

    pub fn menu_items(&self, row: &Row) -> Vec<(String, Action)> {
        let id = || row.app.id.clone();
        let main = self.main_action(row);
        let mut items = vec![("Details".to_string(), Action::Details(id()))];
        let mut add = |label: String, action: Action| {
            if main.as_ref() != Some(&action) {
                items.push((label, action));
            }
        };
        let Some(installed) = row.found.installed else {
            if matches!(
                self.activity.get(&row.app.id),
                Some(Activity::Failed { log: Some(_), .. })
            ) {
                add("Open the log".into(), Action::Log(id()));
            }
            return items;
        };
        add("Open".into(), Action::Open(id()));
        let by_hand = installed.owner == Owner::ByHand && row.found.state == AppState::Current;
        if row.found.state == AppState::VersionUnknown {
            add(format!("Install {}", row.app.version), Action::Update(id()));
        } else if by_hand {
            add(
                format!("Reinstall {}", row.app.version),
                Action::Update(id()),
            );
        }
        if matches!(
            self.activity.get(&row.app.id),
            Some(Activity::Failed { log: Some(_), .. })
        ) {
            add("Open the log".into(), Action::Log(id()));
        }
        if installed.owner == Owner::Stoa {
            add("Uninstall".into(), Action::Uninstall(id()));
        }
        items
    }

    pub fn is_idle(&self, id: &str) -> bool {
        self.activity
            .get(id)
            .is_none_or(|a| matches!(a, Activity::Failed { .. }))
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Local(local) => self.replace_rows(local),
            Event::Checking => self.checking = true,
            Event::Checked(result) => self.checked_with(result),
            Event::Looked(purpose, looks) => self.looked(purpose, looks),
            Event::Progress(step) => self.progress(step),
            Event::Finished(result) => self.finish(result),
            Event::Problem(error) => self.say(error.to_string()),
        }
    }

    fn replace_rows(&mut self, local: Local) {
        self.rows = local.rows;
        self.own = local.own;
        self.old = local.old;
        self.last_check = local.last_check;
        self.auto_check = local.auto_check;
        self.loaded = true;
        self.selected = self.selected.min(self.lines().saturating_sub(1));
        if let Screen::App(id) = &self.screen
            && self.row(id).is_none()
        {
            self.go(Screen::Home);
        }
    }

    fn checked_with(&mut self, result: Result<(), Error>) {
        self.checking = false;
        match result {
            Ok(()) => {
                if self.is_offline() {
                    self.banner = None;
                }
            }
            Err(Error::Cancelled) => {}
            Err(e) => {
                let text = match e {
                    Error::Network(_) => "Couldn't reach GitHub. Your apps still work.".into(),
                    e => e.to_string(),
                };
                self.banner = Some(Banner {
                    text,
                    can_retry: true,
                });
            }
        }
    }

    fn looked(&mut self, purpose: Purpose, looks: Vec<Look>) {
        if self.dialog.is_some() {
            return;
        }
        if purpose == Purpose::UpdateAll {
            let picks: Vec<Pick> = looks
                .into_iter()
                .filter(|l| self.is_idle(&l.id))
                .map(|l| Pick {
                    on: !l.running || l.can_close,
                    id: l.id,
                    running: l.running,
                    can_close: l.can_close,
                })
                .collect();
            if !picks.is_empty() {
                self.show(Dialog::UpdateAll(picks));
            }
            return;
        }
        let Some(look) = looks.into_iter().next().filter(|l| self.is_idle(&l.id)) else {
            return;
        };
        let id = look.id.clone();
        match purpose {
            _ if look.running && !look.can_close => {
                self.show(Dialog::CloseFirst { id, purpose });
            }
            Purpose::Uninstall => self.show(Dialog::Uninstall(look)),
            _ if look.running => self.show(Dialog::Update { id }),
            _ => self.add(&id, Kind::Install, false, None),
        }
    }

    fn progress(&mut self, step: Step) {
        let Some(work) = &self.current else { return };
        let now = match (work.kind, step) {
            (_, Step::Downloading { done, total }) => Activity::Downloading { done, total },
            (_, Step::Closing) => Activity::Closing,
            (Kind::Install, Step::Installing) => Activity::Installing,
            (Kind::Uninstall, Step::Installing) => Activity::Removing,
        };
        self.activity.insert(work.app.id.clone(), now);
    }

    fn finish(&mut self, result: Result<Removed, Error>) {
        let Some(work) = self.current.take() else {
            return;
        };
        self.finished += 1;
        let id = work.app.id.clone();
        self.activity.remove(&id);
        match result {
            Ok(_) if work.app.is_own() => {
                self.out.push(Command::Restart(work.app.version));
                return;
            }
            Ok(removed) => {
                if let Some(first) = removed.changed_files.first() {
                    let more = match removed.changed_files.len() {
                        1 => String::new(),
                        n => format!(" and {} more", n - 1),
                    };
                    self.say(format!(
                        "Kept {}{more}, because it was changed after installing.",
                        first.display()
                    ));
                }
            }
            Err(Error::Cancelled) => {}
            Err(e) => {
                let (why, log) = match e {
                    Error::Installer { why, log } => (why, Some(log)),
                    e => (e.to_string(), None),
                };
                let kind = work.kind;
                self.activity
                    .insert(id, Activity::Failed { kind, why, log });
            }
        }
        self.start_next();
    }

    pub fn say(&mut self, text: String) {
        self.banner = Some(Banner {
            text,
            can_retry: false,
        });
    }

    fn add(&mut self, id: &str, kind: Kind, close_running: bool, choices: Option<Vec<String>>) {
        if !self.is_idle(id) || self.is_updating_own() {
            return;
        }
        let Some(app) = self.row(id).map(|r| r.app.clone()) else {
            return;
        };
        self.activity.insert(id.to_string(), Activity::Waiting);
        self.batch += 1;
        let own_is_last = self.queue.back().is_some_and(|w| w.app.is_own());
        let at = self.queue.len() - usize::from(own_is_last);
        let work = Work {
            app,
            kind,
            close_running,
            choices,
        };
        self.queue.insert(at, work);
        if self.current.is_none() {
            self.start_next();
        }
    }

    fn start_next(&mut self) {
        let Some(work) = self.queue.pop_front() else {
            self.batch = 0;
            self.finished = 0;
            return;
        };
        let activity = match work.kind {
            Kind::Install => Activity::Starting,
            Kind::Uninstall => Activity::Removing,
        };
        self.activity.insert(work.app.id.clone(), activity);
        self.current = Some(work.clone());
        self.out.push(Command::Start(Box::new(work)));
    }

    fn skip(&mut self, id: &str) {
        if let Some(at) = self.queue.iter().position(|w| w.app.id == id) {
            self.queue.remove(at);
            self.batch -= 1;
            self.activity.remove(id);
        }
    }

    fn look(&mut self, purpose: Purpose, id: &str) {
        if self.is_idle(id)
            && let Some(app) = self.row(id).map(|r| r.app.clone())
        {
            self.out.push(Command::Look(purpose, vec![app]));
        }
    }

    pub fn check(&mut self) {
        if !self.checking {
            self.checking = true;
            self.out.push(Command::Check);
        }
    }

    fn lines(&self) -> usize {
        self.rows.len() + self.old.len()
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.scroll = 0.0;
        self.focus = None;
        self.hover = None;
        self.menu = None;
        self.reveal = self.screen == Screen::Home;
    }

    fn show(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.dialog_scroll = 0.0;
        self.menu = None;
        self.focus = None;
        self.hover = None;
        self.pressed = None;
    }

    fn close_overlay(&mut self) {
        self.dialog = None;
        self.menu = None;
        self.focus = None;
        self.hover = None;
    }

    pub fn activate(&mut self, action: Action) {
        let menu = self.menu.take();
        match action {
            Action::Row(at) => {
                self.selected = at;
                if let Some(row) = self.rows.get(at) {
                    self.go(Screen::App(row.app.id.clone()));
                }
            }
            Action::More(id) => {
                let anchor = self
                    .hits
                    .iter()
                    .find(|h| h.action == Action::More(id.clone()))
                    .map(|h| h.rect);
                if let Some(anchor) = anchor.filter(|_| menu.is_none_or(|m| m.id != id)) {
                    self.menu = Some(Menu { id, anchor });
                    self.hover = None;
                    self.focus = None;
                }
            }
            Action::Details(id) => self.go(Screen::App(id)),
            Action::Open(id) => {
                if let Some(row) = self.row(&id) {
                    self.out.push(Command::Open(Box::new(row.app.clone())));
                }
            }
            Action::Install(id) => self.install(&id),
            Action::Update(id) => self.look(Purpose::Update, &id),
            Action::Uninstall(id) => self.look(Purpose::Uninstall, &id),
            Action::Log(id) => {
                if let Some(Activity::Failed { log: Some(log), .. }) = self.activity.get(&id) {
                    self.out.push(Command::OpenLog(log.clone()));
                }
            }
            Action::RemoveOld(at) => {
                if let Some(old) = self.old.get(at) {
                    self.show(Dialog::RemoveOld(old.clone()));
                }
            }
            Action::Skip(id) => self.skip(&id),
            Action::Cancel => self.out.push(Command::Cancel),
            Action::StopAfter => {
                while let Some(id) = self.queue.back().map(|w| w.app.id.clone()) {
                    self.skip(&id);
                }
            }
            Action::Check | Action::Retry => self.check(),
            Action::UpdateAll => {
                let apps: Vec<App> = self.updates().map(|r| r.app.clone()).collect();
                if !apps.is_empty() && !self.is_offline() {
                    self.out.push(Command::Look(Purpose::UpdateAll, apps));
                }
            }
            Action::Help => self.show(Dialog::Help),
            Action::Back => self.go(Screen::Home),
            Action::Link(link) => self.out.push(Command::OpenLink(link)),
            Action::Toggle(at) => self.toggle(at),
            Action::ToggleAutoCheck => {
                self.auto_check = !self.auto_check;
                self.out.push(Command::SetAutoCheck(self.auto_check));
            }
            Action::Confirm => self.confirm(),
            Action::Dismiss => self.close_overlay(),
            Action::CloseBanner => self.banner = None,
            Action::Close => self.out.push(Command::Close),
        }
    }

    fn install(&mut self, id: &str) {
        let Some(row) = self.row(id) else { return };
        let offered = stoa_engine::choices(&row.app);
        if offered.is_empty() && stoa_engine::notice(&row.app).is_none() {
            self.add(id, Kind::Install, false, None);
        } else {
            let picked = offered.iter().map(|t| t.default).collect();
            let id = id.to_string();
            self.show(Dialog::Install { id, picked });
        }
    }

    fn toggle(&mut self, at: usize) {
        match &mut self.dialog {
            Some(Dialog::Install { picked, .. }) => {
                if let Some(on) = picked.get_mut(at) {
                    *on = !*on;
                }
            }
            Some(Dialog::UpdateAll(picks)) => {
                if let Some(pick) = picks.get_mut(at).filter(|p| !p.is_blocked()) {
                    pick.on = !pick.on;
                }
            }
            _ => {}
        }
    }

    pub fn can_confirm(&self) -> bool {
        match &self.dialog {
            Some(Dialog::UpdateAll(picks)) => picks.iter().any(|p| p.on),
            other => other.is_some(),
        }
    }

    fn confirm(&mut self) {
        if !self.can_confirm() {
            return;
        }
        let dialog = self.dialog.take();
        self.close_overlay();
        match dialog {
            Some(Dialog::Install { id, picked }) => {
                let choices = self.row(&id).map(|row| {
                    let offered = stoa_engine::choices(&row.app).iter().zip(&picked);
                    offered
                        .filter(|(_, on)| **on)
                        .map(|(t, _)| t.id.clone())
                        .collect()
                });
                self.add(&id, Kind::Install, false, choices);
            }
            Some(Dialog::Update { id }) => self.add(&id, Kind::Install, true, None),
            Some(Dialog::UpdateAll(picks)) => {
                for pick in picks.iter().filter(|p| p.on) {
                    self.add(&pick.id, Kind::Install, pick.running, None);
                }
            }
            Some(Dialog::Uninstall(look)) => {
                self.add(&look.id, Kind::Uninstall, look.running, None);
            }
            Some(Dialog::RemoveOld(old)) => self.out.push(Command::RemoveOld(old)),
            Some(Dialog::CloseFirst { id, purpose }) => self.look(purpose, &id),
            Some(Dialog::Help) | None => {}
        }
    }

    pub fn key(&mut self, key: Key) {
        self.hover = None;
        if self.dialog.is_some() || self.menu.is_some() {
            self.overlay_key(key);
            return;
        }
        let page = match &self.screen {
            Screen::App(id) => Some(id.clone()),
            Screen::Home => None,
        };
        let selected = self.selected;
        match key {
            Key::Tab => self.cycle(1),
            Key::BackTab => self.cycle(-1),
            Key::Space => self.press_focus(),
            Key::Enter if self.focus.is_some() => self.press_focus(),
            Key::Enter => match &page {
                Some(id) => self.run_main(id),
                None => match self.rows.get(selected) {
                    Some(row) => self.run_main(&row.app.id.clone()),
                    None => self.activate(Action::RemoveOld(selected - self.rows.len())),
                },
            },
            Key::Escape if self.focus.is_some() => self.focus = None,
            Key::Escape | Key::Left if page.is_some() => self.go(Screen::Home),
            Key::Escape => self.out.push(Command::Close),
            Key::Left => {}
            Key::Right if page.is_none() => {
                if let Some(row) = self.rows.get(selected) {
                    self.go(Screen::App(row.app.id.clone()));
                }
            }
            Key::Right => {}
            Key::Up if page.is_none() => self.select(selected.saturating_sub(1)),
            Key::Down if page.is_none() => self.select(selected + 1),
            Key::Home if page.is_none() => self.select(0),
            Key::End if page.is_none() => self.select(usize::MAX),
            Key::Up => self.move_page(-40.0),
            Key::Down => self.move_page(40.0),
            Key::PageUp => self.move_page(-self.page),
            Key::PageDown => self.move_page(self.page),
            Key::Home => self.move_page(-self.scroll),
            Key::End => self.move_page(self.max_scroll),
            Key::Update => {
                let id = page.or_else(|| Some(self.rows.get(selected)?.app.id.clone()));
                if let Some(row) = id.and_then(|id| self.row(&id))
                    && row.found.state == AppState::UpdateAvailable
                {
                    let id = row.app.id.clone();
                    self.look(Purpose::Update, &id);
                }
            }
            Key::UpdateAll => self.activate(Action::UpdateAll),
            Key::Check => self.check(),
            Key::Help => self.show(Dialog::Help),
        }
    }

    fn overlay_key(&mut self, key: Key) {
        match key {
            Key::Tab | Key::Down => self.cycle(1),
            Key::BackTab | Key::Up => self.cycle(-1),
            Key::Escape => self.close_overlay(),
            Key::Help if matches!(self.dialog, Some(Dialog::Help)) => self.close_overlay(),
            Key::Space => self.press_focus(),
            Key::Enter if self.focus.is_some() => self.press_focus(),
            Key::Enter if self.dialog.is_some() => self.confirm(),
            Key::PageUp => self.move_page(-120.0),
            Key::PageDown => self.move_page(120.0),
            _ => {}
        }
    }

    fn run_main(&mut self, id: &str) {
        if let Some(action) = self.row(id).and_then(|r| self.main_action(r)) {
            self.activate(action);
        }
    }

    fn press_focus(&mut self) {
        if let Some(action) = self.focus.clone() {
            self.activate(action);
        }
    }

    fn select(&mut self, at: usize) {
        self.selected = at.min(self.lines().saturating_sub(1));
        self.focus = None;
        self.reveal = true;
    }

    fn cycle(&mut self, by: isize) {
        let stops: Vec<&Action> = self
            .hits
            .iter()
            .map(|h| &h.action)
            .filter(|a| !matches!(a, Action::Row(_)))
            .collect();
        if stops.is_empty() {
            return;
        }
        let at = self
            .focus
            .as_ref()
            .and_then(|f| stops.iter().position(|a| *a == f));
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(stops.len() as isize) as usize,
            None if by > 0 => 0,
            None => stops.len() - 1,
        };
        self.focus = Some(stops[next].clone());
        self.reveal = true;
    }

    fn move_page(&mut self, by: f32) {
        self.wheel(by);
    }

    pub fn wheel(&mut self, by: f32) -> bool {
        let (scroll, max) = if self.dialog.is_some() {
            (&mut self.dialog_scroll, self.max_dialog_scroll)
        } else {
            (&mut self.scroll, self.max_scroll)
        };
        let before = *scroll;
        *scroll = (before + by).clamp(0.0, max);
        let moved = *scroll != before;
        if moved {
            self.menu = None;
            self.hover = None;
        }
        moved
    }

    fn at(&self, x: f32, y: f32) -> Option<&Hit> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y) && h.visible.is_none_or(|v| v.contains(x, y)))
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        let hover = self.at(x, y).map(|h| h.action.clone());
        let changed = hover != self.hover;
        self.hover = hover;
        changed
    }

    pub fn pointer_leave(&mut self) -> bool {
        self.pressed = None;
        self.hover.take().is_some()
    }

    pub fn press(&mut self, x: f32, y: f32) {
        self.pointer_move(x, y);
        self.focus = None;
        self.pressed = self.hover.clone();
        if self.pressed.is_none() {
            self.menu = None;
        }
    }

    pub fn release(&mut self, x: f32, y: f32) {
        self.pointer_move(x, y);
        let pressed = self.pressed.take();
        if let Some(action) = pressed.filter(|p| self.hover.as_ref() == Some(p)) {
            if let Some(at) = self.line_of(&action) {
                self.selected = at;
            }
            self.activate(action);
        }
    }

    fn line_of(&self, action: &Action) -> Option<usize> {
        let id = match action {
            Action::More(id)
            | Action::Open(id)
            | Action::Install(id)
            | Action::Update(id)
            | Action::Uninstall(id)
            | Action::Skip(id) => id,
            Action::RemoveOld(at) => return Some(self.rows.len() + at),
            _ => return None,
        };
        self.rows.iter().position(|r| r.app.id == *id)
    }
}
