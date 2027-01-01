use std::time::Instant;

use stoa_core::ThemeMode;
use stoa_engine::{Engine, now};
use stoa_ui::{Assets, Event, HEIGHT, Ui, WIDTH, paint};
use tiny_skia::Pixmap;

use crate::{controller::local, target};

pub fn run() -> Result<(), String> {
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    let engine = Engine::from_env().map_err(|e| e.to_string())?;
    let mut ui = Ui::new(ThemeMode::Dark, now());
    ui.handle(Event::Local(local(&engine).0));
    let apps = ms(start);
    let mut assets = Assets::load();
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT).ok_or("no memory")?;
    paint(&mut ui, &mut target(&mut pixmap, 1.0), &mut assets);
    let first = ms(start);
    let again = Instant::now();
    paint(&mut ui, &mut target(&mut pixmap, 1.0), &mut assets);
    println!(
        "{{\"apps\":{},\"apps_ms\":{apps:.1},\"first_frame_ms\":{first:.1},\"next_frame_ms\":{:.1},\"private_mb\":{:.1}}}",
        ui.rows.len(),
        ms(again),
        private_bytes().unwrap_or(0) as f64 / 1e6
    );
    Ok(())
}

#[cfg(target_os = "linux")]
fn private_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("RssAnon:"))?;
    let kilobytes: u64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

#[cfg(windows)]
fn private_bytes() -> Option<u64> {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: `memory` is valid for writes of `size` bytes.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &raw mut memory, size) };
    (ok != 0).then_some(memory.PagefileUsage as u64)
}
