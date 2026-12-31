pub mod archive;
pub mod catalog;
#[cfg_attr(not(target_os = "linux"), expect(dead_code))]
mod download;
mod engine;
mod error;
mod fetch;
mod legacy;
mod paths;
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
#[cfg_attr(not(target_os = "linux"), path = "unsupported.rs")]
mod platform;
mod store;

pub use engine::{Engine, Installation, Job, Outcome, Removed, Step};
pub use error::Error;
pub use fetch::Fetch;
pub use legacy::OldApp;
pub use paths::Paths;
pub use store::Lock;

pub type Result<T> = std::result::Result<T, Error>;
