use stoa_core::AppState;

use super::{BUTTON, Button, HEADER, Look, Status, View, amount, short, status, tidy};
use crate::{
    canvas::{Rect, Style},
    icons::Icon,
    state::{Action, Activity, Kind, Row},
};

struct Note {
    icon: Option<Icon>,
    text: String,
    button: Option<Button<'static>>,
}

const SMALL: Style = Style::regular(13.0, 17.0);

impl View<'_> {
    pub(super) fn home(&mut self) {
        let list = HEADER + self.banner_height();
        if self.ui.rows.is_empty() {
            self.empty(list);
        } else {
            self.list(list);
        }
        self.visible = None;
        let below = self.hits.len();
        self.home_header();
        self.banner();
        self.hits.rotate_left(below);
    }

    fn banner_height(&self) -> f32 {
        self.note()
            .map_or(0.0, |note| 12.0 + self.note_box(&note).1)
    }

    fn note(&self) -> Option<Note> {
        let ui = self.ui;
        if let Some(banner) = &ui.banner {
            let (icon, button) = if banner.can_retry {
                let retry = Button::new("Try again", Look::Line, Action::Retry);
                let enabled = !ui.checking;
                (Icon::Offline, Button { enabled, ..retry })
            } else {
                let close = Button::icon(Icon::Close, Look::Quiet, Action::CloseBanner);
                (Icon::Help, close)
            };
            return Some(Note {
                icon: Some(icon),
                text: banner.text.clone(),
                button: Some(button),
            });
        }
        let own = ui.own_update()?;
        let name = format!("{} {}", own.app.name, own.app.version);
        let (text, button) = match (ui.activity.get(&own.app.id), own.found.state) {
            (Some(Activity::Failed { why, .. }), _) => (
                format!("{} wasn't updated. {why}", own.app.name),
                "Try again",
            ),
            (Some(Activity::Waiting), _) => (format!("{name} comes after the apps."), "Skip"),
            (Some(Activity::Starting), _) => (format!("Downloading {name}"), "Cancel"),
            (Some(Activity::Downloading { done, total }), _) => {
                let amount = amount(*done, *total);
                (format!("Downloading {name}, {amount}"), "Cancel")
            }
            (Some(_), _) => (
                format!("Installing {name}. Stoa opens again by itself."),
                "",
            ),
            (None, AppState::ManagedByPacman) => {
                (format!("{name} is available. Update it with pacman."), "")
            }
            (None, AppState::InstalledElsewhere) => (
                format!("{name} is available. This copy can't update itself."),
                "Download",
            ),
            (None, _) => (format!("{name} is available."), "Update Stoa"),
        };
        let action = match own.found.state {
            AppState::InstalledElsewhere => {
                Some(Action::Link(format!("{}/releases/latest", own.app.repo)))
            }
            _ => ui.main_action(own),
        };
        Some(Note {
            icon: None,
            text,
            button: action
                .filter(|_| !button.is_empty())
                .map(|action| Button::new(button, Look::Line, action)),
        })
    }

    fn note_box(&self, note: &Note) -> (Vec<String>, f32) {
        let button = note.button.as_ref();
        let button = button.map_or(0.0, |b| self.button_width(b) + 10.0);
        let room = self.w - 32.0 - 44.0 - 14.0 - button;
        let text = self.c.wrap(&note.text, room, Style::regular(13.5, 19.0));
        let h = (text.len() as f32 * 19.0 + 20.0).max(54.0);
        (text, h)
    }

    fn banner(&mut self) {
        let Some(note) = self.note() else {
            return;
        };
        let (text, h) = self.note_box(&note);
        let under = Rect::new(0.0, HEADER, self.w, 12.0 + h);
        self.c.fill(under, 0.0, self.pal.bg);
        let area = Rect::new(16.0, HEADER + 12.0, self.w - 32.0, h);
        self.c.border(area, 12.0, 1.0, self.pal.line_strong);
        let middle = area.y + h / 2.0;
        match note.icon {
            Some(icon) => {
                let (x, y) = (area.x + 14.0, middle - 9.0);
                self.c.icon(icon, x, y, 18.0, 1.75, self.pal.text);
            }
            None => {
                self.c.app_icon("stoa", area.x + 11.0, middle - 12.0, 24.0);
            }
        }
        let style = Style::regular(13.5, 19.0);
        let top = middle - text.len() as f32 * 9.5;
        self.lines(&text, area.x + 44.0, top, style, self.pal.text);
        let buttons = note.button.into_iter().collect();
        self.buttons_right(area.right() - 10.0, middle - 16.0, 32.0, 8.0, buttons);
    }

    fn home_header(&mut self) {
        self.header_bar();
        self.c.app_icon("stoa", 20.0, 14.0, 32.0);
        let ui = self.ui;
        let narrow = self.is_narrow();
        let working = ui.current.is_some();
        let mut buttons = Vec::new();
        if working {
            if !ui.queue.is_empty() {
                let label = "Stop after this one";
                buttons.push(Button::new(label, Look::Soft, Action::StopAfter));
            }
        } else if !ui.rows.is_empty() {
            let refresh = Button::icon(Icon::Refresh, Look::Quiet, Action::Check);
            buttons.push(Button {
                label: if narrow { "" } else { "Check now" },
                enabled: !ui.checking,
                ..refresh
            });
            if ui.updates().next().is_some() && !ui.is_offline() {
                buttons.push(Button::new("Update all", Look::Lit, Action::UpdateAll));
            }
        }
        buttons.extend(self.window_buttons());
        let left = self.buttons_right(self.w - 20.0, 13.0, 34.0, 8.0, buttons);

        let (title, sub) = (self.title(), self.subtitle());
        let style = Style::title(20.0, 24.0);
        let title = self.c.fit(&title, left - 66.0, style);
        let end = 66.0 + self.c.text(&title, 66.0, 18.0, style, self.pal.text);
        let style = Style::regular(13.5, 20.0);
        let sub = self.c.fit(&sub, left - end - 12.0, style);
        if sub.chars().count() > 3 {
            self.c.text(&sub, end + 12.0, 21.0, style, self.pal.muted);
        }
    }

    fn title(&self) -> String {
        let ui = self.ui;
        if let Some(work) = &ui.current {
            let is_new = ui
                .row(&work.app.id)
                .is_some_and(|r| r.found.installed.is_none());
            let verb = match work.kind {
                Kind::Uninstall => "Uninstalling",
                Kind::Install if is_new => "Installing",
                Kind::Install => "Updating",
            };
            return if ui.batch > 1 {
                format!("{verb} {} of {}", ui.finished + 1, ui.batch)
            } else {
                format!("{verb} {}", work.app.name)
            };
        }
        match ui.updates().count() {
            _ if ui.rows.is_empty() => "Stoa Hub".into(),
            0 if ui.rows.iter().all(|r| r.found.installed.is_none()) => {
                "Nothing installed yet".into()
            }
            0 => "Up to date".into(),
            1 => "1 update".into(),
            n => format!("{n} updates"),
        }
    }

    fn subtitle(&self) -> String {
        let ui = self.ui;
        match &ui.current {
            Some(_) if ui.queue.is_empty() => String::new(),
            Some(work) => {
                let names = ui.queue.iter().map(|w| w.app.name.as_str());
                let names: Vec<&str> = [work.app.name.as_str()].into_iter().chain(names).collect();
                names.join(", then ")
            }
            None if ui.rows.is_empty() => String::new(),
            None => ui.checked(),
        }
    }

    fn empty(&mut self, top: f32) {
        let ui = self.ui;
        if !ui.loaded {
            return;
        }
        let (title, text) = if ui.checking {
            (
                "Loading the apps",
                "This needs the internet the first time.",
            )
        } else {
            (
                "No apps to show yet",
                "Stoa needs the internet once to load the list of apps.",
            )
        };
        let y = top + (self.h - top) / 2.0 - 60.0;
        for (text, y, style, color) in [
            (title, y, Style::title(20.0, 26.0), self.pal.text),
            (text, y + 32.0, Style::regular(14.5, 22.0), self.pal.muted),
        ] {
            let x = (self.w - self.c.measure(text, style)) / 2.0;
            self.c.text(text, x, y, style, color);
        }
        if !ui.checking && ui.banner.is_none() {
            let button = Button::new("Load the apps", Look::Lit, Action::Check);
            let w = self.button_width(&button);
            self.button(Rect::new((self.w - w) / 2.0, y + 72.0, w, 34.0), button);
        }
    }

    fn list(&mut self, top: f32) {
        let ui = self.ui;
        let narrow = self.is_narrow();
        let (height, edge) = if narrow { (62.0, 10.0) } else { (74.0, 17.0) };
        let count = ui.rows.len() + ui.old.len();
        let content = count as f32 * (height + 1.0) - 1.0 + edge * 2.0;
        let area = Rect::new(0.0, top, self.w, self.h - top);
        self.max_scroll = (content - area.h).max(0.0);
        self.page = area.h - height;
        self.visible = Some(area);
        for at in 0..count {
            let y = top + edge + at as f32 * (height + 1.0) - ui.scroll;
            let rect = Rect::new(10.0, y, self.w - 20.0, height);
            let selected = at == ui.selected;
            if selected {
                self.c.fill(rect, 12.0, self.pal.surface);
            } else if self.is_hot(&Action::Row(at)) {
                self.c.fill(rect, 12.0, self.pal.panel);
            }
            match ui.rows.get(at) {
                Some(row) => {
                    self.hit(rect, Action::Row(at));
                    self.row(rect, row, selected);
                }
                None => self.old_row(rect, at - ui.rows.len(), selected),
            }
        }
        self.scrollbar(area, ui.scroll, self.max_scroll);
    }

    fn row(&mut self, rect: Rect, row: &Row, selected: bool) {
        let ui = self.ui;
        let id = &row.app.id;
        let middle = rect.y + rect.h / 2.0;
        let more = Rect::new(rect.right() - 36.0, middle - 17.0, 30.0, 34.0);
        if ui.is_idle(id) {
            let action = Action::More(id.clone());
            let open = ui.menu.as_ref().is_some_and(|m| m.id == *id);
            let look = if open { Look::Line } else { Look::Quiet };
            self.main_button(rect, row, selected);
            self.button(more, Button::icon(Icon::More, look, action));
        } else {
            self.main_button(rect, row, selected);
        }
        let status = status(ui, row);
        let text = match ui.activity.get(id) {
            Some(Activity::Failed { why, .. }) => why.clone(),
            Some(Activity::Downloading { .. }) => format!("Downloading {}", row.app.version),
            Some(Activity::Installing) => "Replacing files".into(),
            _ => row.app.summary.clone(),
        };
        self.row_text(rect, id, &row.app.name, &text, &status);
    }

    fn old_row(&mut self, rect: Rect, at: usize, selected: bool) {
        let old = &self.ui.old[at];
        let new = self.ui.row(old.new_id).map_or(old.new_id, |r| &r.app.name);
        let folder = old
            .files
            .iter()
            .find(|f| f.file_name().is_some_and(|n| n == old.id))
            .and_then(|f| f.parent())
            .map_or(String::new(), |f| format!(", in {}", tidy(f)));
        let mut name = old.id.to_string();
        name[..1].make_ascii_uppercase();
        let status = Status {
            version: String::new(),
            label: "No longer updated".into(),
            strong: false,
            dot: false,
            failed: false,
            bar: None,
        };
        let button = Button {
            raised: selected,
            ..Button::new("Remove", Look::Soft, Action::RemoveOld(at))
        };
        let middle = rect.y + rect.h / 2.0;
        self.button(
            Rect::new(rect.right() - 124.0, middle - 17.0, 84.0, 34.0),
            button,
        );
        self.row_text(
            rect,
            old.new_id,
            &format!("Old version of {}", short(new)),
            &format!("{name}{folder}. Removing it keeps your files."),
            &status,
        );
    }

    fn main_button(&mut self, rect: Rect, row: &Row, selected: bool) {
        let Some(action) = self.ui.main_action(row) else {
            return;
        };
        let failed = matches!(
            self.ui.activity.get(&row.app.id),
            Some(Activity::Failed { .. })
        );
        let (label, look) = match &action {
            _ if failed => ("Try again", Look::Line),
            Action::Skip(_) => ("Skip", Look::Soft),
            Action::Cancel => ("Cancel", Look::Soft),
            Action::Install(_) => ("Install", Look::Soft),
            Action::Update(_) => ("Update", Look::Line),
            _ => ("Open", Look::Soft),
        };
        let middle = rect.y + rect.h / 2.0;
        let place = Rect::new(rect.right() - 124.0, middle - 17.0, 84.0, 34.0);
        debug_assert!(self.c.measure(label, BUTTON) < 80.0);
        self.button(
            place,
            Button {
                raised: selected,
                ..Button::new(label, look, action)
            },
        );
    }

    fn row_text(&mut self, rect: Rect, icon: &str, name: &str, text: &str, status: &Status) {
        let narrow = self.is_narrow();
        let (picture, style) = if narrow {
            (40.0, Style::medium(15.0, 21.0))
        } else {
            (44.0, Style::medium(16.0, 21.0))
        };
        let middle = rect.y + rect.h / 2.0;
        self.c
            .app_icon(icon, rect.x + 10.0, middle - picture / 2.0, picture);
        let right = rect.right() - 142.0;
        let left = self.status(right, middle, status);
        let x = rect.x + 10.0 + picture + 14.0;
        let room = left - 16.0 - x;
        let mut text = self.c.wrap(text, room, SMALL);
        if text.len() > 2 {
            let rest = text.split_off(1).join(" ");
            text.push(self.c.fit(&rest, room, SMALL));
        }
        let top = middle - (21.0 + text.len() as f32 * 17.0) / 2.0;
        let name = self.c.fit(name, room, style);
        self.c.text(&name, x, top, style, self.pal.text);
        self.lines(&text, x, top + 21.0, SMALL, self.pal.muted);
    }

    fn status(&mut self, right: f32, middle: f32, status: &Status) -> f32 {
        let color = if status.strong {
            self.pal.text
        } else {
            self.pal.muted
        };
        let (big, small) = (Style::regular(13.5, 17.0), Style::regular(12.5, 16.0));
        if let Some((done, total)) = status.bar {
            let w = if self.is_narrow() { 140.0 } else { 210.0 };
            self.c
                .text_right(&status.version, right, middle - 15.0, big, color);
            self.progress_bar(right - w, middle + 10.0, w, done, total);
            return right - w;
        }
        let top = if status.version.is_empty() {
            middle - 8.0
        } else {
            middle + 2.0
        };
        let first = self
            .c
            .text_right(&status.version, right, middle - 18.0, big, color);
        let color = if status.failed {
            self.pal.red_text
        } else {
            color
        };
        let mut second = self.c.text_right(&status.label, right, top, small, color);
        if status.dot {
            self.c.dot(second - 10.5, top + 8.0, 3.5, self.pal.red);
            second -= 14.0;
        }
        first.min(second)
    }
}

pub(super) fn can_uninstall(row: &Row) -> bool {
    row.found.state != AppState::NotInstalled
        && row
            .found
            .installed
            .is_some_and(|i| i.owner == stoa_core::Owner::Stoa)
}
