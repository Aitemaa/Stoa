use std::collections::HashMap;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use stoa_core::Rgba;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint,
    Stroke, Transform,
};

use crate::icons::{self, Icon};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub size: f32,
    pub line: f32,
    pub weight: Weight,
}

impl Style {
    pub const fn regular(size: f32, line: f32) -> Self {
        Self::new(size, line, Weight::Regular)
    }

    pub const fn medium(size: f32, line: f32) -> Self {
        Self::new(size, line, Weight::Medium)
    }

    pub const fn title(size: f32, line: f32) -> Self {
        Self::new(size, line, Weight::SemiBold)
    }

    const fn new(size: f32, line: f32, weight: Weight) -> Self {
        Self { size, line, weight }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub const fn right(&self) -> f32 {
        self.x + self.w
    }

    pub const fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub const fn grow(&self, by: f32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.w + by * 2.0,
            self.h + by * 2.0,
        )
    }
}

pub struct Assets {
    fonts: [FontRef<'static>; 3],
    app_icons: HashMap<(String, u32), Option<Pixmap>>,
}

impl Assets {
    pub fn load() -> Self {
        let font = |bytes: &'static [u8]| FontRef::try_from_slice(bytes).expect("built-in font");
        Self {
            fonts: [
                font(include_bytes!("../../../assets/fonts/Archivo-Regular.ttf")),
                font(include_bytes!("../../../assets/fonts/Archivo-Medium.ttf")),
                font(include_bytes!(
                    "../../../assets/fonts/ArchivoSemiExpanded-SemiBold.ttf"
                )),
            ],
            app_icons: HashMap::new(),
        }
    }

    fn font(&self, weight: Weight) -> &FontRef<'static> {
        &self.fonts[weight as usize]
    }
}

pub struct Canvas<'a> {
    pixmap: PixmapMut<'a>,
    assets: &'a mut Assets,
    scale: f32,
}

impl<'a> Canvas<'a> {
    pub fn new(pixmap: PixmapMut<'a>, assets: &'a mut Assets, scale: f32) -> Self {
        Self {
            pixmap,
            assets,
            scale,
        }
    }

    pub fn clear(&mut self, color: Rgba) {
        self.pixmap.fill(to_color(color));
    }

    pub fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if let Some(path) = rounded(self.snap(rect), radius * self.scale) {
            self.fill_path(&path, color);
        }
    }

    pub fn border(&mut self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        let width = (width * self.scale).floor().max(1.0);
        let inner = self.snap(rect).grow(-width / 2.0);
        if let Some(path) = rounded(inner, radius * self.scale - width / 2.0) {
            self.stroke_path(&path, width, color);
        }
    }

    pub fn line_h(&mut self, x: f32, y: f32, w: f32, color: Rgba) {
        let mut line = self.snap(Rect::new(x, y, w, 1.0));
        line.h = self.scale.floor().max(1.0);
        if let Some(path) = rounded(line, 0.0) {
            self.fill_path(&path, color);
        }
    }

    pub fn dot(&mut self, x: f32, y: f32, radius: f32, color: Rgba) {
        let s = self.scale;
        if let Some(path) = PathBuilder::from_circle(x * s, y * s, radius * s) {
            self.fill_path(&path, color);
        }
    }

    pub fn shadow(&mut self, rect: Rect, radius: f32, color: Rgba) {
        const LAYERS: u8 = 12;
        for layer in 0..LAYERS {
            let spread = f32::from(LAYERS - layer) * 2.0 - 8.0;
            let mut shape = rect.grow(spread);
            shape.y += 12.0;
            self.fill(
                shape,
                (radius + spread).max(0.0),
                color.with_alpha(color.a / LAYERS / 2),
            );
        }
    }

    pub fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32, width: f32, color: Rgba) {
        let unit = size / 24.0 * self.scale;
        let place = Transform::from_row(unit, 0.0, 0.0, unit, x * self.scale, y * self.scale);
        if let Some(path) = icons::path(icon).and_then(|p| p.transform(place)) {
            self.stroke_path(&path, width * unit, color);
        }
    }

    pub fn app_icon(&mut self, id: &str, x: f32, y: f32, size: f32) -> bool {
        let pixels = (size * self.scale).round().max(1.0) as u32;
        let icon = self
            .assets
            .app_icons
            .entry((id.to_string(), pixels))
            .or_insert_with(|| icons::app(id, pixels));
        if let Some(icon) = icon {
            self.pixmap.draw_pixmap(
                (x * self.scale).round() as i32,
                (y * self.scale).round() as i32,
                icon.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        icon.is_some()
    }

    pub fn measure(&self, text: &str, style: Style) -> f32 {
        let font = self.assets.font(style.weight);
        let font = font.as_scaled(em(font, style.size));
        let mut width = 0.0;
        let mut previous = None;
        for c in text.chars().map(typeset) {
            let glyph = font.glyph_id(c);
            width += previous.map_or(0.0, |p| font.kern(p, glyph)) + font.h_advance(glyph);
            previous = Some(glyph);
        }
        width
    }

    pub fn text(&mut self, text: &str, x: f32, y: f32, style: Style, color: Rgba) -> f32 {
        let font = self.assets.font(style.weight);
        let size = em(font, style.size * self.scale);
        let scaled = font.as_scaled(size);
        let height = scaled.ascent() - scaled.descent();
        let baseline =
            (y * self.scale + (style.line * self.scale - height) / 2.0 + scaled.ascent()).round();
        let (width, rows) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let pixels = self.pixmap.data_mut();
        let start = x * self.scale;
        let mut pen = start;
        let mut previous = None;
        for c in text.chars().map(typeset) {
            let id = scaled.glyph_id(c);
            pen += previous.map_or(0.0, |p| scaled.kern(p, id));
            let glyph = id.with_scale_and_position(size, point(pen, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let corner = outline.px_bounds().min;
                let (left, top) = (corner.x as i32, corner.y as i32);
                outline.draw(|gx, gy, cover| {
                    let (px, py) = (left + gx as i32, top + gy as i32);
                    if (0..width).contains(&px) && (0..rows).contains(&py) {
                        let at = (py * width + px) as usize * 4;
                        blend(&mut pixels[at..at + 4], color, cover);
                    }
                });
            }
            pen += scaled.h_advance(id);
            previous = Some(id);
        }
        (pen - start) / self.scale
    }

    pub fn text_right(&mut self, text: &str, right: f32, y: f32, style: Style, color: Rgba) -> f32 {
        let x = right - self.measure(text, style);
        self.text(text, x, y, style, color);
        x
    }

    pub fn fit(&self, text: &str, width: f32, style: Style) -> String {
        if self.measure(text, style) <= width {
            return text.to_string();
        }
        let mut short = text.to_string();
        while short.pop().is_some() {
            let candidate = format!("{}…", short.trim_end());
            if self.measure(&candidate, style) <= width {
                return candidate;
            }
        }
        String::new()
    }

    pub fn wrap(&self, text: &str, width: f32, style: Style) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split(' ').filter(|w| !w.is_empty()) {
            let longer = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if line.is_empty() || self.measure(&longer, style) <= width {
                line = longer;
            } else {
                lines.push(self.fit(&line, width, style));
                line = word.to_string();
            }
        }
        if !line.is_empty() {
            lines.push(self.fit(&line, width, style));
        }
        lines
    }

    pub fn save(&self) -> Vec<u8> {
        self.pixmap.as_ref().data().to_vec()
    }

    pub fn restore_outside(&mut self, saved: &[u8], rect: Rect) {
        let rect = self.snap(rect);
        let row = self.pixmap.width() as usize * 4;
        let top = (rect.y.max(0.0) as usize * row).min(saved.len());
        let bottom = (rect.bottom().max(0.0) as usize * row).min(saved.len());
        let pixels = self.pixmap.data_mut();
        pixels[..top].copy_from_slice(&saved[..top]);
        pixels[bottom..].copy_from_slice(&saved[bottom..]);
    }

    fn snap(&self, rect: Rect) -> Rect {
        let at = |v: f32| (v * self.scale).round();
        let (x, y) = (at(rect.x), at(rect.y));
        Rect::new(x, y, at(rect.right()) - x, at(rect.bottom()) - y)
    }

    fn fill_path(&mut self, path: &Path, color: Rgba) {
        let paint = paint(color);
        let still = Transform::identity();
        self.pixmap
            .fill_path(path, &paint, FillRule::Winding, still, None);
    }

    fn stroke_path(&mut self, path: &Path, width: f32, color: Rgba) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(path, &paint(color), &stroke, Transform::identity(), None);
    }
}

fn em(font: &FontRef, size: f32) -> PxScale {
    let units = font.units_per_em().unwrap_or(1000.0);
    PxScale::from(size * font.height_unscaled() / units)
}

fn typeset(c: char) -> char {
    if c == '\'' { '’' } else { c }
}

fn blend(pixel: &mut [u8], color: Rgba, cover: f32) {
    let alpha = (cover.min(1.0) * f32::from(color.a)) as u32;
    let mix = |new: u8, old: u8| {
        ((u32::from(new) * alpha + u32::from(old) * (255 - alpha) + 127) / 255) as u8
    };
    pixel[0] = mix(color.r, pixel[0]);
    pixel[1] = mix(color.g, pixel[1]);
    pixel[2] = mix(color.b, pixel[2]);
    pixel[3] = mix(255, pixel[3]);
}

fn to_color(c: Rgba) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a)
}

fn paint(color: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(to_color(color));
    paint
}

fn rounded(rect: Rect, radius: f32) -> Option<Path> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    let Rect { x, y, w, h } = rect;
    let r = radius.clamp(0.0, w.min(h) / 2.0);
    if r == 0.0 {
        let rect = tiny_skia::Rect::from_xywh(x, y, w, h)?;
        return Some(PathBuilder::from_rect(rect));
    }
    let (right, bottom) = (x + w, y + h);
    let k = r * 0.447_715_2;
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.cubic_to(right - k, y, right, y + k, right, y + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - k, right - k, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.cubic_to(x + k, bottom, x, bottom - k, x, bottom - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + k, x + k, y, x + r, y);
    path.close();
    path.finish()
}
