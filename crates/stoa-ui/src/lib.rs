mod canvas;
mod icons;
pub mod sample;
mod state;
mod view;

pub use canvas::{Assets, Rect};
pub use state::*;
pub use view::{HEADER, HEIGHT, MIN_HEIGHT, MIN_WIDTH, Target, WIDTH, paint};
