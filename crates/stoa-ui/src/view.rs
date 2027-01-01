mod dialog;
mod home;
mod page;

use std::{env, path::Path};

use stoa_core::{AppState, Palette, Rgba, size};
use tiny_skia::PixmapMut;

use crate::{
    canvas::{Assets, Canvas, Rect, Style},
    icons::Icon,
    state::{Action, Activity, Hit, Kind, Row, Screen, Ui},
};

pub const WIDTH: u32 = 880;
pub const HEIGHT: u32 = 695;
pub const MIN_WIDTH: u32 = 560;
pub const MIN_HEIGHT: u32 = 480;

const NARROW: f32 = 720.0;
pub const HEADER: f32 = 60.0;
const BUTTON: Style = Style::medium(13.5, 34.0);

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Lit,
    Line,
    Soft,
    Quiet,
}

struct Button<'a> {
    label: &'a str,
    icon: Option<Icon>,
    look: Look,
    action: Action,
    raised: bool,
    enabled: bool,
}

impl<'a> Button<'a> {
    fn new(label: &'a str, look: Look, action: Action) -> Self {
        Self {
            label,
            icon: None,
            look,
            action,
            raised: false,
            enabled: true,
        }
    }

    fn icon(icon: Icon, look: Look, action: Action) -> Self {
        Self {
            icon: Some(icon),
            ..Self::new("", look, action)
        }
    }
}

struct View<'a> {
    c: Canvas<'a>,
    ui: &'a Ui,
    pal: Palette,
    w: f32,
    h: f32,
    hits: Vec<Hit>,
    visible: Option<Rect>,
    max_scroll: f32,
    max_dialog_scroll: f32,
    page: f32,
}

pub struct Target<'a> {
    pub pixels: &'a mut [u8],
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

pub fn paint(ui: &mut Ui, target: &mut Target, assets: &mut Assets) {
    paint_once(ui, target, assets);
    if settle(ui) {
        paint_once(ui, target, assets);
    }
}

fn paint_once(ui: &mut Ui, target: &mut Target, assets: &mut Assets) {
    let scale = target.scale;
    let (w, h) = (target.width as f32 / scale, target.height as f32 / scale);
    let pixmap = PixmapMut::from_bytes(target.pixels, target.width, target.height);
    let Some(pixmap) = pixmap else { return };
    let mut view = View {
        c: Canvas::new(pixmap, assets, scale),
        ui,
        pal: Palette::of(ui.theme),
        w,
        h,
        hits: Vec::new(),
        visible: None,
        max_scroll: 0.0,
        max_dialog_scroll: 0.0,
        page: h - HEADER,
    };
    view.c.clear(view.pal.bg);
    match &ui.screen {
        Screen::Home => view.home(),
        Screen::App(id) => match ui.row(id) {
            Some(row) => view.app_page(row),
            None => view.home(),
        },
    }
    if ui.menu.is_some() {
        view.menu();
    }
    if ui.dialog.is_some() {
        view.dialog();
    }
    let View {
        hits,
        max_scroll,
        max_dialog_scroll,
        page,
        ..
    } = view;
    ui.hits = hits;
    ui.max_scroll = max_scroll;
    ui.max_dialog_scroll = max_dialog_scroll;
    ui.page = page;
}

fn settle(ui: &mut Ui) -> bool {
    let mut again = false;
    if ui.scroll > ui.max_scroll || ui.dialog_scroll > ui.max_dialog_scroll {
        ui.scroll = ui.scroll.min(ui.max_scroll);
        ui.dialog_scroll = ui.dialog_scroll.min(ui.max_dialog_scroll);
        again = true;
    }
    if let Some(focus) = &ui.focus
        && ui.hits.iter().all(|h| h.action != *focus)
    {
        ui.focus = None;
        again = true;
    }
    if !std::mem::take(&mut ui.reveal) {
        return again;
    }
    let target = match &ui.focus {
        Some(focus) => focus.clone(),
        None => Action::Row(ui.selected),
    };
    let Some(hit) = ui.hits.iter().find(|h| h.action == target) else {
        return again;
    };
    let Some(visible) = hit.visible else {
        return again;
    };
    let margin = 17.0;
    let (above, below) = (
        visible.y + margin - hit.rect.y,
        hit.rect.bottom() + margin - visible.bottom(),
    );
    let by = if above > 0.0 { -above } else { below.max(0.0) };
    ui.wheel(by) || again
}

impl View<'_> {
    fn is_narrow(&self) -> bool {
        self.w < NARROW
    }

    fn hit(&mut self, rect: Rect, action: Action) {
        self.hits.push(Hit {
            rect,
            visible: self.visible,
            action,
        });
    }

    fn is_hot(&self, action: &Action) -> bool {
        self.ui.hover.as_ref() == Some(action)
    }

    fn focus_ring(&mut self, rect: Rect, radius: f32, action: &Action) {
        if self.ui.focus.as_ref() == Some(action) {
            self.c
                .border(rect.grow(3.0), radius + 3.0, 2.0, self.pal.text);
        }
    }

    fn button_width(&self, button: &Button) -> f32 {
        let icon = if button.icon.is_some() { 18.0 } else { 0.0 };
        if button.label.is_empty() {
            return 34.0;
        }
        let gap = if button.icon.is_some() { 8.0 } else { 0.0 };
        self.c.measure(button.label, BUTTON) + icon + gap + 30.0
    }

    fn button(&mut self, rect: Rect, button: Button) {
        let pal = self.pal;
        let hot = button.enabled && self.is_hot(&button.action);
        let (fill, mut text, edge) = match button.look {
            Look::Lit if hot => (Some(pal.lit.with_alpha(222)), pal.on_lit, None),
            Look::Lit => (Some(pal.lit), pal.on_lit, None),
            Look::Line if hot || button.raised => {
                (Some(pal.surface_2), pal.text, Some(pal.line_strong))
            }
            Look::Line => (Some(pal.surface), pal.text, Some(pal.line_strong)),
            Look::Soft if hot => (Some(pal.surface_2), pal.text, Some(pal.line_strong)),
            Look::Soft if button.raised => (None, pal.text, Some(pal.line_strong)),
            Look::Soft => (None, pal.text, Some(pal.line)),
            Look::Quiet if hot => (Some(pal.surface_2), pal.text, None),
            Look::Quiet => (None, pal.muted, None),
        };
        let (mut fill, mut edge) = (fill, edge);
        if !button.enabled {
            (fill, text, edge) = (Some(pal.surface), pal.faint, Some(pal.line));
        }
        if let Some(fill) = fill {
            self.c.fill(rect, 10.0, fill);
        }
        if let Some(edge) = edge {
            self.c.border(rect, 10.0, 1.0, edge);
        }
        let label = self.c.measure(button.label, BUTTON);
        let gap = if button.label.is_empty() { 0.0 } else { 8.0 };
        let icon = button.icon.map_or(0.0, |_| 18.0 + gap);
        let mut x = rect.x + (rect.w - label - icon) / 2.0;
        if let Some(shape) = button.icon {
            let weight = if shape == Icon::More { 2.6 } else { 1.75 };
            let y = rect.y + (rect.h - 18.0) / 2.0;
            self.c.icon(shape, x, y, 18.0, weight, text);
            x += icon;
        }
        let style = Style {
            line: rect.h,
            ..BUTTON
        };
        self.c.text(button.label, x, rect.y, style, text);
        self.focus_ring(rect, 10.0, &button.action);
        if button.enabled {
            self.hit(rect, button.action);
        }
    }

    fn buttons_right(&mut self, right: f32, y: f32, h: f32, gap: f32, all: Vec<Button>) -> f32 {
        let mut x = right;
        for button in all.into_iter().rev() {
            let w = self.button_width(&button);
            x -= w;
            self.button(Rect::new(x, y, w, h), button);
            x -= gap;
        }
        x
    }

    fn window_buttons(&self) -> Vec<Button<'static>> {
        let mut buttons = vec![Button::icon(Icon::Help, Look::Quiet, Action::Help)];
        if self.ui.has_close_button {
            buttons.push(Button::icon(Icon::Close, Look::Quiet, Action::Close));
        }
        buttons
    }

    fn header_bar(&mut self) {
        let bar = Rect::new(0.0, 0.0, self.w, HEADER);
        self.c.fill(bar, 0.0, self.pal.panel);
        self.c.line_h(0.0, HEADER - 1.0, self.w, self.pal.line);
    }

    fn progress_bar(&mut self, x: f32, y: f32, w: f32, done: u64, total: u64) {
        let part = (done as f32 / total.max(1) as f32).clamp(0.0, 1.0);
        self.c
            .fill(Rect::new(x, y, w, 4.0), 2.0, self.pal.line_strong);
        self.c
            .fill(Rect::new(x, y, w * part, 4.0), 2.0, self.pal.text);
    }

    fn scrollbar(&mut self, area: Rect, scroll: f32, max: f32) {
        if max <= 0.0 {
            return;
        }
        let track = area.h - 8.0;
        let thumb = (track * area.h / (area.h + max)).max(28.0);
        let y = area.y + 4.0 + (track - thumb) * (scroll / max);
        let bar = Rect::new(area.right() - 7.0, y, 4.0, thumb);
        self.c.fill(bar, 2.0, self.pal.line_strong);
    }

    fn menu(&mut self) {
        let Some(menu) = &self.ui.menu else { return };
        let Some(row) = self.ui.row(&menu.id) else {
            return;
        };
        let items = self.ui.menu_items(row);
        let widest = items
            .iter()
            .map(|(label, _)| self.c.measure(label, BUTTON))
            .fold(0.0, f32::max);
        let (w, h) = ((widest + 36.0).max(168.0), items.len() as f32 * 34.0 + 12.0);
        let x = menu.anchor.right() - w;
        let below = menu.anchor.bottom() + 4.0;
        let y = if below + h > self.h - 8.0 {
            menu.anchor.y - 4.0 - h
        } else {
            below
        };
        let panel = Rect::new(x, y, w, h);
        self.hits.clear();
        self.visible = None;
        self.c.shadow(panel, 12.0, self.pal.shadow);
        self.c.fill(panel, 12.0, self.pal.panel);
        self.c.border(panel, 12.0, 1.0, self.pal.line_strong);
        for (i, (label, action)) in items.into_iter().enumerate() {
            let item = Rect::new(x + 6.0, y + 6.0 + i as f32 * 34.0, w - 12.0, 34.0);
            if self.is_hot(&action) || self.ui.focus.as_ref() == Some(&action) {
                self.c.fill(item, 8.0, self.pal.surface_2);
            }
            self.c
                .text(&label, item.x + 12.0, item.y, BUTTON, self.pal.text);
            self.hit(item, action);
        }
    }

    fn lines(&mut self, lines: &[String], x: f32, y: f32, style: Style, color: Rgba) -> f32 {
        for (i, line) in lines.iter().enumerate() {
            self.c
                .text(line, x, y + i as f32 * style.line, style, color);
        }
        lines.len() as f32 * style.line
    }

    fn link(&mut self, text: &str, x: f32, y: f32, url: String) -> f32 {
        let style = Style::regular(13.5, 20.0);
        let action = Action::Link(url);
        let color = if self.is_hot(&action) {
            self.pal.muted
        } else {
            self.pal.text
        };
        let w = self.c.text(text, x, y, style, color);
        self.c.line_h(x, y + 19.0, w, color);
        let rect = Rect::new(x, y, w, 22.0);
        self.focus_ring(rect, 4.0, &action);
        self.hit(Rect::new(x - 4.0, y - 1.0, w + 8.0, 24.0), action);
        x + w
    }
}

struct Status {
    version: String,
    label: String,
    strong: bool,
    dot: bool,
    failed: bool,
    bar: Option<(u64, u64)>,
}

fn status(ui: &Ui, row: &Row) -> Status {
    let app = &row.app;
    let latest = app.version.clone();
    let installed = row.found.installed.and_then(|i| i.version);
    let step = match installed {
        Some(old) if old.to_string() != latest => format!("{old} → {latest}"),
        _ => latest.clone(),
    };
    let busy = |version: String, label: &str| Status {
        version,
        label: label.into(),
        strong: true,
        dot: false,
        failed: false,
        bar: None,
    };
    let calm = |version: String, label: String| Status {
        strong: false,
        ..busy(version, &label)
    };
    if let Some(activity) = ui.activity.get(&app.id) {
        return match activity {
            Activity::Waiting => {
                let first = ui.current.as_ref().map_or("", |w| short(&w.app.name));
                calm(step, format!("Waiting for {first}"))
            }
            Activity::Starting => busy(step, "Starting"),
            Activity::Downloading { done, total } => Status {
                bar: Some((*done, *total)),
                ..busy(amount(*done, *total), "")
            },
            Activity::Closing => busy(step, "Closing the app"),
            Activity::Installing => busy(latest, "Installing, can't be stopped now"),
            Activity::Removing => busy(
                installed.map_or(String::new(), |v| v.to_string()),
                "Uninstalling",
            ),
            Activity::Failed { kind, .. } => Status {
                failed: true,
                ..busy(step, failure(*kind, installed.is_some()))
            },
        };
    }
    let now = installed.map_or(String::new(), |v| v.to_string());
    let label = row.found.state.label().to_string();
    match row.found.state {
        AppState::UpdateAvailable => Status {
            dot: true,
            ..busy(step, &label)
        },
        AppState::NotInstalled => {
            let bytes = stoa_engine::download_size(app).unwrap_or(0);
            calm(size(bytes), label)
        }
        AppState::VersionUnknown => calm(label, format!("Latest is {latest}")),
        _ => calm(now, label),
    }
}

fn failure(kind: Kind, installed: bool) -> &'static str {
    match kind {
        Kind::Uninstall => "Uninstall failed",
        Kind::Install if installed => "Update failed",
        Kind::Install => "Install failed",
    }
}

fn amount(done: u64, total: u64) -> String {
    let (done, total) = (size(done.min(total)), size(total));
    let unit = |text: &str| text.rsplit(' ').next().map(String::from);
    match done.rsplit_once(' ') {
        Some((number, _)) if unit(&done) == unit(&total) => format!("{number} of {total}"),
        _ => format!("{done} of {total}"),
    }
}

fn short(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

fn tidy(path: &Path) -> String {
    let home = env::home_dir().filter(|_| cfg!(unix));
    match home.and_then(|home| Some(path.strip_prefix(home).ok()?.to_path_buf())) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_share_a_unit_when_they_can() {
        assert_eq!(amount(502_000, 810_000), "502 of 810 KB");
        assert_eq!(amount(502_000, 6_500_000), "502 KB of 6.5 MB");
        assert_eq!(amount(3_200_000, 6_500_000), "3.2 of 6.5 MB");
    }
}
