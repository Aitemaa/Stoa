use stoa_core::{AppState, Owner, date, size};

use super::{Button, HEADER, Look, View, failure, home::can_uninstall, status, tidy};
use crate::{
    canvas::{Rect, Style},
    icons::Icon,
    state::{Action, Activity, Row},
};

const TEXT: Style = Style::regular(14.5, 22.0);
const FACT: Style = Style::regular(13.5, 18.0);
const FACTS: f32 = 300.0;

impl View<'_> {
    pub(super) fn app_page(&mut self, row: &Row) {
        let area = Rect::new(0.0, HEADER, self.w, self.h - HEADER);
        self.visible = Some(area);
        let (left, right) = (28.0, self.w - 28.0);
        let mut y = HEADER + 28.0 - self.ui.scroll;
        y = self.hero(row, left, right, y);
        y = self.activity(row, left, right, y) + 26.0;
        let end = if self.is_narrow() {
            let end = self.story(row, left, right, y);
            self.facts(row, left, right, end + 26.0)
        } else {
            let column = right - FACTS;
            let end = self.story(row, left, column - 40.0, y);
            end.max(self.facts(row, column, right, y))
        };
        self.max_scroll = (end + 24.0 + self.ui.scroll - self.h).max(0.0);
        self.scrollbar(area, self.ui.scroll, self.max_scroll);

        self.visible = None;
        let below = self.hits.len();
        self.header_bar();
        let back = Button {
            label: "All apps",
            ..Button::icon(Icon::Back, Look::Quiet, Action::Back)
        };
        let w = self.button_width(&back);
        self.button(Rect::new(12.0, 13.0, w, 34.0), back);
        let buttons = self.window_buttons();
        self.buttons_right(self.w - 20.0, 13.0, 34.0, 8.0, buttons);
        self.hits.rotate_left(below);
    }

    fn hero(&mut self, row: &Row, left: f32, right: f32, y: f32) -> f32 {
        let app = &row.app;
        self.c.app_icon(&app.id, left, y, 84.0);
        let update = format!("Update to {}", app.version);
        let install = format!("Install {}", app.version);
        let mut buttons = Vec::new();
        let main = self.ui.main_action(row);
        let open = Action::Open(app.id.clone());
        let can_open = row.found.installed.is_some() && self.ui.is_idle(&app.id);
        if can_open && main.as_ref() != Some(&open) {
            buttons.push(Button::new("Open", Look::Line, open));
        }
        if let Some(action) = main {
            let failed = matches!(self.ui.activity.get(&app.id), Some(Activity::Failed { .. }));
            let (label, look) = match &action {
                _ if failed => ("Try again", Look::Lit),
                Action::Update(_) => (update.as_str(), Look::Lit),
                Action::Install(_) => ("Install", Look::Lit),
                Action::Skip(_) => ("Skip", Look::Line),
                Action::Cancel => ("Cancel", Look::Line),
                _ => ("Open", Look::Lit),
            };
            buttons.push(Button::new(label, look, action));
        }
        if row.found.state == AppState::VersionUnknown && self.ui.activity.is_empty() {
            let action = Action::Update(app.id.clone());
            buttons.insert(0, Button::new(&install, Look::Line, action));
        }
        let edge = self.buttons_right(right, y + 22.0, 40.0, 8.0, buttons);
        let x = left + 104.0;
        let style = Style::title(28.0, 34.0);
        let name = self.c.fit(&app.name, edge - x, style);
        let text = Style::regular(15.0, 21.0);
        let summary = self.c.wrap(&app.summary, edge - x, text);
        let top = y + (84.0 - 38.0 - summary.len() as f32 * 21.0) / 2.0;
        self.c.text(&name, x, top, style, self.pal.text);
        self.lines(&summary, x, top + 38.0, text, self.pal.muted);
        y + 84.0
    }

    fn activity(&mut self, row: &Row, left: f32, right: f32, y: f32) -> f32 {
        let Some(activity) = self.ui.activity.get(&row.app.id) else {
            return y;
        };
        let y = y + 20.0;
        match activity {
            Activity::Failed { kind, why, .. } => {
                let label = failure(*kind, row.found.installed.is_some());
                self.c
                    .text(label, left, y, Style::medium(14.5, 22.0), self.pal.red_text);
                let why = self.c.wrap(why, right - left, TEXT);
                y + 22.0 + self.lines(&why, left, y + 22.0, TEXT, self.pal.text)
            }
            Activity::Downloading { done, total } => {
                let text = format!("Downloading {}", super::amount(*done, *total));
                self.c.text(&text, left, y, FACT, self.pal.text);
                self.progress_bar(left, y + 26.0, right - left, *done, *total);
                y + 30.0
            }
            _ => {
                let label = status(self.ui, row).label;
                self.c.text(&label, left, y, FACT, self.pal.text);
                y + 18.0
            }
        }
    }

    fn story(&mut self, row: &Row, left: f32, right: f32, mut y: f32) -> f32 {
        let app = &row.app;
        let heading = Style::title(16.0, 22.0);
        if let Some(notice) = stoa_engine::notice(app) {
            self.c
                .text("Before you use it", left, y, heading, self.pal.text);
            let text = self.c.wrap(&notice.text, right - left, TEXT);
            y += 34.0;
            y += self.lines(&text, left, y, TEXT, self.pal.text) + 8.0;
            self.link("How to set it up", left, y, notice.link.clone());
            y += 48.0;
        }
        let title = format!("What changed in {}", app.version);
        self.c.text(&title, left, y, heading, self.pal.text);
        y += 34.0;
        let lines: Vec<&str> = app.notes.lines().map(str::trim).collect();
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let item = line.strip_prefix("- ");
            let is_heading =
                item.is_none() && lines.get(i + 1).is_some_and(|l| l.starts_with("- "));
            let indent = if item.is_some() { 16.0 } else { 0.0 };
            let style = if is_heading {
                Style::medium(14.5, 22.0)
            } else {
                TEXT
            };
            let text = self
                .c
                .wrap(item.unwrap_or(line), right - left - indent, style);
            if item.is_some() {
                self.c.dot(left + 4.0, y + 11.5, 1.75, self.pal.muted);
            }
            y += self.lines(&text, left + indent, y, style, self.pal.text);
            y += if is_heading { 4.0 } else { 10.0 };
        }
        y += 10.0;
        let notes = format!("{}/releases/tag/v{}", app.repo, app.version);
        let x = self.link("Full release notes", left, y, notes);
        self.link("Source code", x + 20.0, y, app.repo.clone());
        y + 22.0
    }

    fn facts(&mut self, row: &Row, left: f32, right: f32, mut y: f32) -> f32 {
        let app = &row.app;
        let found = &row.found;
        let installed = match found.installed {
            None => "No".to_string(),
            Some(i) => i
                .version
                .map_or("Version unknown".into(), |v| v.to_string()),
        };
        let latest = match date(&app.released) {
            Some(date) => format!("{}, {date}", app.version),
            None => app.version.clone(),
        };
        let mut facts = vec![("Installed", installed), ("Latest", latest)];
        if let Some(bytes) = stoa_engine::download_size(app) {
            facts.push(("Download", size(bytes)));
        }
        let whole_names = app.replaces.replace(' ', "\u{a0}").replace(",\u{a0}", ", ");
        facts.push(("Replaces", whole_names));
        facts.push(("License", app.license.clone()));
        match found.installed.map(|i| i.owner) {
            Some(Owner::Pacman) => facts.push(("Managed by", "pacman".into())),
            Some(Owner::Elsewhere | Owner::ByHand) => {
                if let Some(path) = &found.path {
                    facts.push(("Location", tidy(path)));
                }
            }
            Some(Owner::Stoa) | None => {}
        }
        for (name, value) in facts {
            self.c.line_h(left, y, right - left, self.pal.line);
            let name_width = self.c.text(name, left, y + 10.0, FACT, self.pal.muted);
            let room = (right - left - name_width - 16.0).min(190.0_f32.max((right - left) * 0.6));
            let value = self.c.wrap(&value, room, FACT);
            for (i, line) in value.iter().enumerate() {
                let y = y + 10.0 + i as f32 * 18.0;
                self.c.text_right(line, right, y, FACT, self.pal.text);
            }
            y += value.len().max(1) as f32 * 18.0 + 20.0;
        }
        self.c.line_h(left, y, right - left, self.pal.line);
        if can_uninstall(row) && self.ui.is_idle(&app.id) {
            let button = Button::new("Uninstall", Look::Quiet, Action::Uninstall(app.id.clone()));
            let w = self.button_width(&button);
            y += 14.0;
            self.button(Rect::new(left - 14.0, y, w, 34.0), button);
            y += 34.0;
        }
        y
    }
}
