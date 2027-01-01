pub mod archive;
pub mod catalog;
mod download;
mod engine;
mod error;
mod fetch;
mod legacy;
mod paths;
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
#[cfg_attr(windows, path = "windows/mod.rs")]
mod platform;
mod process;
mod store;
#[cfg(feature = "test-catalog")]
mod test_catalog;

pub use engine::{Engine, Installation, Job, Outcome, Removed, Step, now};
pub use error::Error;
pub use fetch::Fetch;
pub use legacy::OldApp;
pub use paths::Paths;
pub use platform::{choices, download_size, notice};
pub use store::{Lock, Settings};

pub type Result<T> = std::result::Result<T, Error>;
