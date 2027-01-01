use stoa_core::size;

use super::{Button, Look, View, short, tidy};
use crate::{
    canvas::{Rect, Style},
    icons::Icon,
    state::{Action, Dialog, Row},
};

const TITLE: Style = Style::title(20.0, 26.0);
const NAME: Style = Style::medium(14.5, 20.0);
const TEXT: Style = Style::regular(14.0, 20.0);
const NOTE: Style = Style::regular(13.0, 18.0);
const PAD: f32 = 24.0;

const KEYS: [(&str, &str); 9] = [
    ("Up, Down", "Select an app"),
    ("Enter", "Open, install or update it"),
    ("Right", "Show its details"),
    ("Tab, Space", "Move to a button and press it"),
    ("U", "Update the selected app"),
    ("Shift U", "Update all"),
    ("Ctrl R", "Check for updates"),
    ("? or F1", "Show this list"),
    ("Esc", "Go back or close the window"),
];

enum Part {
    Text(Vec<String>, bool),
    Gap(f32),
    Option {
        at: Option<usize>,
        on: bool,
        enabled: bool,
        icon: Option<String>,
        title: String,
        side: String,
        sub: String,
        note: Vec<String>,
    },
    Key(&'static str, &'static str),
    Link(String, String),
}

impl Part {
    fn height(&self) -> f32 {
        match self {
            Self::Text(lines, _) => lines.len() as f32 * TEXT.line,
            Self::Gap(h) => *h,
            Self::Option {
                icon, sub, note, ..
            } => {
                let sub = if sub.is_empty() { 0.0 } else { 18.0 };
                let note = match note.len() {
                    0 => 0.0,
                    n => 4.0 + n as f32 * NOTE.line,
                };
                let pad = if icon.is_some() { 28.0 } else { 24.0 };
                1.0 + pad + NAME.line + sub + note
            }
            Self::Key(..) => 30.0,
            Self::Link(..) => 24.0,
        }
    }
}

struct Content {
    icon: Option<String>,
    title: String,
    sub: String,
    parts: Vec<Part>,
    cancel: Option<&'static str>,
    confirm: String,
}

impl View<'_> {
    pub(super) fn dialog(&mut self) {
        let Some(dialog) = &self.ui.dialog else {
            return;
        };
        let w = 460.0_f32.min(self.w - 32.0);
        let Some(content) = self.content(dialog, w - PAD * 2.0) else {
            return;
        };
        let head = if content.icon.is_some() { 44.0 } else { 26.0 };
        let wanted: f32 = content.parts.iter().map(Part::height).sum();
        let fixed = PAD + head + 16.0 + 22.0 + 34.0 + PAD;
        let shown = wanted.min(self.h - 32.0 - fixed);
        let h = fixed + shown;
        let panel = Rect::new((self.w - w) / 2.0, ((self.h - h) / 2.0).round(), w, h);

        self.hits.clear();
        self.visible = None;
        self.c
            .fill(Rect::new(0.0, 0.0, self.w, self.h), 0.0, self.pal.scrim);
        self.c.shadow(panel, 20.0, self.pal.shadow);
        self.c.fill(panel, 20.0, self.pal.panel);
        self.c.border(panel, 20.0, 1.0, self.pal.line_strong);

        let (x, right) = (panel.x + PAD, panel.right() - PAD);
        let y = panel.y + PAD;
        let mut title_x = x;
        if let Some(icon) = &content.icon {
            self.c.app_icon(icon, x, y, 44.0);
            title_x += 58.0;
        }
        let title = self.c.fit(&content.title, right - title_x, TITLE);
        self.c.text(&title, title_x, y, TITLE, self.pal.text);
        if !content.sub.is_empty() {
            let style = Style::regular(13.5, 18.0);
            self.c
                .text(&content.sub, title_x, y + 26.0, style, self.pal.muted);
        }

        let area = Rect::new(panel.x + 1.0, y + head + 16.0, w - 2.0, shown);
        self.max_dialog_scroll = (wanted - shown).max(0.0);
        let clip = self.max_dialog_scroll > 0.0;
        let saved = clip.then(|| self.c.save());
        self.visible = Some(area);
        let mut y = area.y - self.ui.dialog_scroll;
        for part in &content.parts {
            self.part(part, x, right, y);
            y += part.height();
        }
        if let Some(saved) = saved {
            self.c.restore_outside(&saved, area);
            self.scrollbar(area, self.ui.dialog_scroll, self.max_dialog_scroll);
        }
        self.visible = None;

        let mut buttons = Vec::new();
        if let Some(label) = content.cancel {
            buttons.push(Button::new(label, Look::Soft, Action::Dismiss));
        }
        buttons.push(Button {
            enabled: self.ui.can_confirm(),
            ..Button::new(&content.confirm, Look::Lit, Action::Confirm)
        });
        self.buttons_right(right, panel.bottom() - PAD - 34.0, 34.0, 8.0, buttons);
    }

    fn part(&mut self, part: &Part, x: f32, right: f32, y: f32) {
        let pal = self.pal;
        match part {
            Part::Gap(_) => {}
            Part::Text(lines, strong) => {
                let color = if *strong { pal.text } else { pal.muted };
                self.lines(lines, x, y, TEXT, color);
            }
            Part::Key(keys, what) => {
                self.c.line_h(x, y, right - x, pal.line);
                let style = Style::regular(13.5, 30.0);
                self.c.text(what, x, y, style, pal.text);
                self.c.text_right(keys, right, y, style, pal.muted);
            }
            Part::Link(label, url) => {
                self.link(label, x, y, url.clone());
            }
            Part::Option {
                at,
                on,
                enabled,
                icon,
                title,
                side,
                sub,
                note,
            } => {
                self.c.line_h(x, y, right - x, pal.line);
                let action = at.map_or(Action::ToggleAutoCheck, Action::Toggle);
                let hot = *enabled && self.is_hot(&action);
                let top = y + 1.0 + if icon.is_some() { 14.0 } else { 12.0 };
                let shift = if icon.is_some() { 8.0 } else { 0.0 };
                let place = Rect::new(x, top + shift, 20.0, 20.0);
                self.check(place, *on, *enabled, hot);
                self.focus_ring(place, 6.0, &action);
                let mut left = x + 32.0;
                if let Some(icon) = icon {
                    self.c.app_icon(icon, left, top, 36.0);
                    left += 48.0;
                }
                let color = if *enabled { pal.text } else { pal.muted };
                self.c.text(title, left, top, NAME, color);
                let style = Style::regular(13.5, 20.0);
                self.c.text_right(side, right, top, style, pal.muted);
                let mut below = top + 20.0;
                if !sub.is_empty() {
                    self.c.text(sub, left, below, NOTE, pal.muted);
                    below += 18.0;
                }
                self.lines(note, left, below + 4.0, NOTE, pal.text);
                if *enabled {
                    let row = Rect::new(x, y + 1.0, right - x, part.height() - 1.0);
                    self.hit(row, action);
                }
            }
        }
    }

    fn check(&mut self, place: Rect, on: bool, enabled: bool, hot: bool) {
        let pal = self.pal;
        if on {
            self.c.fill(place, 6.0, pal.lit);
            self.c.icon(
                Icon::Check,
                place.x + 3.0,
                place.y + 3.0,
                14.0,
                2.5,
                pal.on_lit,
            );
            return;
        }
        let edge = match (enabled, hot) {
            (false, _) => pal.line_strong,
            (_, true) => pal.text,
            _ => pal.muted,
        };
        self.c.border(place, 6.0, 1.0, edge);
    }

    fn content(&self, dialog: &Dialog, width: f32) -> Option<Content> {
        let text = |text: &str| Part::Text(self.c.wrap(text, width, TEXT), true);
        let simple = |title: String, parts: Vec<Part>, confirm: &str| Content {
            icon: None,
            title,
            sub: String::new(),
            parts,
            cancel: Some("Cancel"),
            confirm: confirm.into(),
        };
        let row = |id: &str| self.ui.row(id);
        Some(match dialog {
            Dialog::Install { id, picked } => self.install_dialog(row(id)?, picked, width),
            Dialog::Update { id } => {
                let app = &row(id)?.app;
                let name = short(&app.name);
                simple(
                    format!("{} is running", app.name),
                    vec![text(&format!(
                        "Stoa will close it, install {} and open it again. Anything unsaved in {name} may be lost.",
                        app.version
                    ))],
                    &format!("Close {name} and update"),
                )
            }
            Dialog::UpdateAll(picks) => {
                let parts = picks.iter().enumerate().filter_map(|(at, pick)| {
                    let row = row(&pick.id)?;
                    let old = row.found.installed?.version?;
                    let note = match (pick.running, pick.can_close) {
                        (false, _) => "",
                        (true, true) => {
                            "Running, and will be closed. Anything unsaved may be lost. It opens again after the update."
                        }
                        (true, false) => "Running, and Stoa can't close it. Close it yourself to update it.",
                    };
                    Some(Part::Option {
                        at: Some(at),
                        on: pick.on,
                        enabled: !pick.is_blocked(),
                        icon: Some(pick.id.clone()),
                        title: row.app.name.clone(),
                        side: format!("{old} → {}", row.app.version),
                        sub: size(stoa_engine::download_size(&row.app)?),
                        note: self.c.wrap(note, width - 80.0, NOTE),
                    })
                });
                let parts = parts.collect();
                let on: Vec<_> = picks.iter().filter(|p| p.on).collect();
                let closing: Vec<_> = on.iter().filter(|p| p.running).collect();
                let confirm = match closing[..] {
                    [] => "Update".into(),
                    [one] => format!("Close {} and update", short(&row(&one.id)?.app.name)),
                    _ => format!("Close {} apps and update", closing.len()),
                };
                let title = match on.len() {
                    0 => "Choose what to update".into(),
                    1 => "Update 1 app".into(),
                    n => format!("Update {n} apps"),
                };
                simple(title, parts, &confirm)
            }
            Dialog::Uninstall(look) => {
                let app = &row(&look.id)?.app;
                let name = short(&app.name);
                let mut parts = Vec::new();
                if look.running {
                    parts.push(text(&format!(
                        "{name} is running and will be closed. Anything unsaved in it may be lost."
                    )));
                    parts.push(Part::Gap(12.0));
                }
                if look.user_data.is_empty() {
                    parts.push(text("Your own files are not touched."));
                } else {
                    parts.push(text("Your settings and files stay in:"));
                    let paths = look
                        .user_data
                        .iter()
                        .map(|p| self.c.fit(&tidy(p), width, TEXT));
                    parts.push(Part::Text(paths.collect(), false));
                }
                let confirm = if look.running {
                    format!("Close {name} and uninstall")
                } else {
                    "Uninstall".into()
                };
                simple(format!("Uninstall {}?", app.name), parts, &confirm)
            }
            Dialog::RemoveOld(old) => {
                let paths = |files: &[std::path::PathBuf]| {
                    let lines = files.iter().map(|p| self.c.fit(&tidy(p), width, TEXT));
                    Part::Text(lines.collect(), false)
                };
                let mut parts = vec![text("This removes:"), paths(&old.files)];
                if !old.data.is_empty() {
                    parts.extend([Part::Gap(12.0), text("Your settings and files stay in:")]);
                    parts.push(paths(&old.data));
                }
                let new = row(old.new_id).map_or(old.new_id, |r| short(&r.app.name));
                simple(format!("Remove the old version of {new}?"), parts, "Remove")
            }
            Dialog::CloseFirst { id, .. } => {
                let app = &row(id)?.app;
                simple(
                    format!("Close {} first", short(&app.name)),
                    vec![text(&format!(
                        "{} is running and Stoa can't close it for you. Close it, then try again.",
                        app.name
                    ))],
                    "Try again",
                )
            }
            Dialog::Help => {
                let mut parts = vec![Part::Option {
                    at: None,
                    on: self.ui.auto_check,
                    enabled: true,
                    icon: None,
                    title: "Check for updates when Stoa opens".into(),
                    side: String::new(),
                    sub: "At most once every 6 hours".into(),
                    note: Vec::new(),
                }];
                parts.extend(KEYS.iter().map(|(k, what)| Part::Key(k, what)));
                Content {
                    icon: Some("stoa".into()),
                    title: "Stoa Hub".into(),
                    sub: format!("Version {}", env!("CARGO_PKG_VERSION")),
                    parts,
                    cancel: None,
                    confirm: "Done".into(),
                }
            }
        })
    }

    fn install_dialog(&self, row: &Row, picked: &[bool], width: f32) -> Content {
        let app = &row.app;
        let offered = stoa_engine::choices(app);
        let mut parts: Vec<Part> = offered
            .iter()
            .zip(picked)
            .enumerate()
            .map(|(at, (task, on))| Part::Option {
                at: Some(at),
                on: *on,
                enabled: true,
                icon: None,
                title: curly(&task.label),
                side: String::new(),
                sub: task.hint.clone().unwrap_or_default(),
                note: Vec::new(),
            })
            .collect();
        if let Some(notice) = stoa_engine::notice(app) {
            if !parts.is_empty() {
                parts.push(Part::Gap(8.0));
            }
            parts.push(Part::Text(self.c.wrap(&notice.text, width, TEXT), true));
            parts.push(Part::Gap(6.0));
            parts.push(Part::Link("How to set it up".into(), notice.link.clone()));
        }
        let bytes = stoa_engine::download_size(app).unwrap_or(0);
        Content {
            icon: Some(app.id.clone()),
            title: format!("Install {}", app.name),
            sub: format!("Version {}, {}", app.version, size(bytes)),
            parts,
            cancel: Some("Cancel"),
            confirm: "Install".into(),
        }
    }
}

fn curly(text: &str) -> String {
    let mut open = false;
    text.chars()
        .map(|c| match c {
            '"' => {
                open = !open;
                if open { '“' } else { '”' }
            }
            c => c,
        })
        .collect()
}
