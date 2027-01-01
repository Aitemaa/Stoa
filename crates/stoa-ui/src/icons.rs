use tiny_skia::{Path, PathBuilder, Pixmap, PremultipliedColorU8};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Refresh,
    Help,
    More,
    Back,
    Check,
    Offline,
    Close,
}

pub fn path(icon: Icon) -> Option<Path> {
    let mut p = PathBuilder::new();
    match icon {
        Icon::Refresh => {
            arc(&mut p, 12.0, 12.0, 8.0, -7.0, -137.0);
            p.line_to(3.0, 9.5);
            polyline(&mut p, &[(3.0, 4.0), (3.0, 9.5), (8.5, 9.5)]);
            arc(&mut p, 12.0, 12.0, 8.0, 173.0, -137.0);
            p.line_to(21.0, 14.5);
            polyline(&mut p, &[(21.0, 20.0), (21.0, 14.5), (15.5, 14.5)]);
        }
        Icon::Help => {
            p.push_circle(12.0, 12.0, 9.0);
            p.move_to(9.5, 9.5);
            p.cubic_to(9.5, 6.2, 14.5, 6.2, 14.5, 9.5);
            p.cubic_to(14.5, 11.5, 12.0, 11.4, 12.0, 13.5);
            polyline(&mut p, &[(12.0, 16.8), (12.0, 16.9)]);
        }
        Icon::More => {
            for x in [5.0, 12.0, 19.0] {
                polyline(&mut p, &[(x, 12.0), (x + 0.01, 12.0)]);
            }
        }
        Icon::Back => {
            polyline(&mut p, &[(19.0, 12.0), (5.0, 12.0)]);
            polyline(&mut p, &[(11.0, 6.0), (5.0, 12.0), (11.0, 18.0)]);
        }
        Icon::Check => polyline(&mut p, &[(5.0, 12.5), (9.5, 17.0), (19.0, 7.5)]),
        Icon::Offline => {
            polyline(&mut p, &[(3.0, 3.0), (21.0, 21.0)]);
            arc(&mut p, 12.0, 19.5, 5.0, -135.0, 90.0);
            arc(&mut p, 12.0, 19.5, 10.0, -135.0, 27.0);
            arc(&mut p, 12.0, 19.5, 10.0, -73.0, 28.0);
            polyline(&mut p, &[(12.0, 20.0), (12.01, 20.0)]);
        }
        Icon::Close => {
            polyline(&mut p, &[(6.0, 6.0), (18.0, 18.0)]);
            polyline(&mut p, &[(18.0, 6.0), (6.0, 18.0)]);
        }
    }
    p.finish()
}

pub fn app(id: &str, size: u32) -> Option<Pixmap> {
    let png: &[u8] = match id {
        "klio" => include_bytes!("../../../assets/apps/klio.png"),
        "argus" => include_bytes!("../../../assets/apps/argus.png"),
        "rhea" => include_bytes!("../../../assets/apps/rhea.png"),
        "enki" => include_bytes!("../../../assets/apps/enki.png"),
        "lyra" => include_bytes!("../../../assets/apps/lyra.png"),
        "iris" => include_bytes!("../../../assets/apps/iris.png"),
        "golem" => include_bytes!("../../../assets/apps/golem.png"),
        "nabu" => include_bytes!("../../../assets/apps/nabu.png"),
        "stoa" => include_bytes!("../../../assets/apps/stoa.png"),
        _ => return None,
    };
    shrink(&Pixmap::decode_png(png).ok()?, size)
}

fn shrink(from: &Pixmap, size: u32) -> Option<Pixmap> {
    let mut to = Pixmap::new(size, size)?;
    let step = from.width() as f32 / size as f32;
    let source = from.pixels();
    let edge = from.width() as usize;
    let span = |i: usize| {
        let (start, end) = (i as f32 * step, (i + 1) as f32 * step);
        (start as usize..(end.ceil() as usize).min(edge)).map(move |p| {
            let cover = (end.min(p as f32 + 1.0) - start.max(p as f32)).max(0.0);
            (p, cover)
        })
    };
    for (i, pixel) in to.pixels_mut().iter_mut().enumerate() {
        let (column, row) = (i % size as usize, i / size as usize);
        let mut sum = [0.0f32; 4];
        let mut total = 0.0;
        for (y, cover_y) in span(row) {
            for (x, cover_x) in span(column) {
                let p = source[y * edge + x];
                let cover = cover_x * cover_y;
                total += cover;
                for (s, v) in sum
                    .iter_mut()
                    .zip([p.red(), p.green(), p.blue(), p.alpha()])
                {
                    *s += f32::from(v) * cover;
                }
            }
        }
        let [r, g, b, a] = sum.map(|v| (v / total).round() as u8);
        *pixel = PremultipliedColorU8::from_rgba(r.min(a), g.min(a), b.min(a), a)?;
    }
    Some(to)
}

fn polyline(path: &mut PathBuilder, points: &[(f32, f32)]) {
    for (i, &(x, y)) in points.iter().enumerate() {
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
}

fn arc(path: &mut PathBuilder, cx: f32, cy: f32, radius: f32, from: f32, sweep: f32) {
    const STEPS: u8 = 24;
    for i in 0..=STEPS {
        let angle = (from + sweep * f32::from(i) / f32::from(STEPS)).to_radians();
        let (x, y) = (cx + radius * angle.cos(), cy + radius * angle.sin());
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
}
