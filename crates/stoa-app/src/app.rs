use std::time::Duration;

use stoa_core::ThemeMode;
use stoa_engine::{Engine, now};
use stoa_ui::{Assets, Command, Key, Target, Ui};

use crate::controller::{Controller, Wake};

const OWN_VERSION: &str = env!("CARGO_PKG_VERSION");
const FIRST_FRAME_WAIT: Duration = Duration::from_millis(40);

pub struct App {
    pub ui: Ui,
    controller: Controller,
    assets: Assets,
    is_closing: bool,
    updated_to: Option<String>,
}

impl App {
    pub fn start(theme: ThemeMode, updated: Option<&str>, wake: Wake) -> Result<Self, String> {
        let engine = Engine::from_env().map_err(|e| e.to_string())?;
        let mut ui = Ui::new(theme, now());
        match updated {
            None => {}
            Some(OWN_VERSION) => ui.say(format!("Stoa Hub was updated to {OWN_VERSION}.")),
            Some(wanted) => ui.say(format!(
                "Stoa Hub {wanted} couldn't be installed, so this is still {OWN_VERSION}."
            )),
        }
        Ok(Self {
            ui,
            controller: Controller::start(engine, wake),
            assets: Assets::load(),
            is_closing: false,
            updated_to: None,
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

    pub fn finish(self) -> Result<(), String> {
        let engine = self.controller.finish();
        match self.updated_to {
            Some(version) => engine.start_updated(&version).map_err(|e| e.to_string()),
            None => Ok(()),
        }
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
            self.is_closing |= matches!(command, Command::Close | Command::Restart(_));
            if let Command::Restart(version) = &command {
                self.updated_to = Some(version.clone());
            }
            self.controller.run(command);
        }
    }
}
