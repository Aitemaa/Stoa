use std::{env, fs, io::Write, path::PathBuf, sync::atomic::AtomicBool};

use crate::{Engine, Error, Fetch, Paths, Result, fetch::copy};

struct Folder(PathBuf);

impl Fetch for Folder {
    fn get(&self, url: &str, max: u64, out: &mut dyn Write, cancel: &AtomicBool) -> Result<()> {
        let file = self.0.join(url.rsplit('/').next().unwrap_or_default());
        let open = move || fs::File::open(&file).map_err(|e| Error::io("open", &file, &e));
        copy(open, max, out, cancel)
    }
}

pub fn engine() -> Option<Result<Engine>> {
    let folder = PathBuf::from(env::var_os("STOA_TEST_CATALOG")?);
    let key = folder.join("key.pub");
    let key = fs::read_to_string(&key).map_err(|e| Error::io("read", &key, &e));
    Some(key.and_then(|key| {
        let paths = Paths::from_env()?;
        Ok(Engine::new(paths, Box::new(Folder(folder)), vec![key]))
    }))
}
