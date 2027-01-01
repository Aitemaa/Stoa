#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod bench;
mod controller;
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod platform;
mod theme;

use std::{env, process::ExitCode};

use stoa_core::ThemeMode;
use stoa_ui::{Assets, HEIGHT, Target, WIDTH, paint, sample};
use tiny_skia::Pixmap;

const HELP: &str = "\
Installs, updates, opens and removes the apps of the suite.

usage: stoa                      open the window
       stoa --version, --help
       stoa --bench-startup      time to the first frame, and memory
       stoa --screenshot <out.png> [--light] [--view <name>] [--size <w>x<h>] [--scale <n>]

For the command line, use stoactl.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None => open(None),
        Some("--updated") => open(args.get(1).map(String::as_str)),
        Some("--version" | "-V") => {
            println!("stoa {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        Some("--bench-startup") => bench::run(),
        Some("--screenshot") => screenshot(&args[1..]),
        Some(other) => {
            eprintln!("stoa: unknown option {other}\nTry stoa --help.");
            return ExitCode::from(64);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("stoa: {why}");
            ExitCode::FAILURE
        }
    }
}

fn open(updated: Option<&str>) -> Result<(), String> {
    platform::run(theme::detect(), updated).inspect_err(|e| platform::report(e))
}

fn screenshot(args: &[String]) -> Result<(), String> {
    let mut out = None;
    let mut mode = ThemeMode::Dark;
    let mut view = "home";
    let (mut size, mut scale) = ((WIDTH, HEIGHT), 1.0f32);
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg {
            "--light" => mode = ThemeMode::Light,
            "--view" => view = value()?,
            "--scale" => scale = value()?.parse().map_err(|_| "--scale needs a number")?,
            "--size" => {
                let (w, h) = value()?.split_once('x').ok_or("--size needs 880x620")?;
                let side = |text: &str| text.parse::<u32>().map_err(|e| format!("--size: {e}"));
                size = (side(w)?, side(h)?);
            }
            path if !path.starts_with('-') && out.is_none() => out = Some(path),
            other => return Err(format!("unknown option {other}")),
        }
    }
    let out = out.ok_or("--screenshot needs a file name")?;
    let mut ui = sample::view(view, mode)
        .ok_or_else(|| format!("no view {view}. Views: {}", sample::VIEWS.join(" ")))?;
    let side = |length: u32| (length as f32 * scale).round() as u32;
    let mut pixmap = Pixmap::new(side(size.0), side(size.1)).ok_or("that size can't be drawn")?;
    paint(
        &mut ui,
        &mut target(&mut pixmap, scale),
        &mut Assets::load(),
    );
    pixmap.save_png(out).map_err(|e| format!("{out}: {e}"))
}

fn target(pixmap: &mut Pixmap, scale: f32) -> Target<'_> {
    let (width, height) = (pixmap.width(), pixmap.height());
    Target {
        pixels: pixmap.data_mut(),
        width,
        height,
        scale,
    }
}
