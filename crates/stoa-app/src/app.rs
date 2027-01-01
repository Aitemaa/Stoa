use std::time::Duration;

use stoa_core::ThemeMode;
use stoa_engine::{Engine, now};
use stoa_ui::{Assets, Command, Key, Target, Ui};

use crate::controller::{Controller, Wake};

const FIRST_FRAME_WAIT: Duration = Duration::from_millis(40);

pub struct App {
    pub ui: Ui,
    controller: Controller,
    assets: Assets,
    is_closing: bool,
}

impl App {
    pub fn start(theme: ThemeMode, wake: Wake) -> Result<Self, String> {
        let engine = Engine::from_env().map_err(|e| e.to_string())?;
        Ok(Self {
            ui: Ui::new(theme, now()),
            controller: Controller::start(engine, wake),
            assets: Assets::load(),
            is_closing: false,
        })
    }

    pub fn wait_for_apps(&mut self) {
        self.controller.first_events(&mut self.ui, FIRST_FRAME_WAIT);
    }

    pub fn deliver(&mut self) -> bool {
        let any = self.controller.deliver(&mut self.ui);
        self.run_commands();
        any
    }

    pub fn tick(&mut self) -> bool {
        self.ui.tick(now())
    }

    pub fn key(&mut self, key: Key) {
        self.ui.key(key);
        self.run_commands();
    }

    pub fn release(&mut self, x: f32, y: f32) {
        self.ui.release(x, y);
        self.run_commands();
    }

    pub fn is_closing(&self) -> bool {
        self.is_closing
    }

    pub fn finish(self) {
        self.controller.finish();
    }

    pub fn paint_bgra(&mut self, mut target: Target) {
        self.ui.now = now();
        stoa_ui::paint(&mut self.ui, &mut target, &mut self.assets);
        for pixel in target.pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }

    fn run_commands(&mut self) {
        for command in std::mem::take(&mut self.ui.out) {
            self.is_closing |= matches!(command, Command::Close);
            self.controller.run(command);
        }
    }
}
