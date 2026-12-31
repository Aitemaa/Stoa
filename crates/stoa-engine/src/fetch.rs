use std::{io::Write, sync::atomic::AtomicBool};

use crate::Result;

pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()>;
}
