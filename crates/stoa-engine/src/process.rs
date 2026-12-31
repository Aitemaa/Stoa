use std::{
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{Error, Result};

pub const POLL: Duration = Duration::from_millis(20);
const QUIT_LIMIT: Duration = Duration::from_secs(10);

pub fn quiet(program: impl AsRef<Path>) -> Command {
    let mut command = Command::new(program.as_ref());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command
}

pub fn quit(
    name: &str,
    command: &Path,
    arguments: &[String],
    is_running: impl Fn() -> bool,
) -> Result<()> {
    let deadline = Instant::now() + QUIT_LIMIT;
    let mut child = quiet(command)
        .args(arguments)
        .spawn()
        .map_err(|e| Error::io("run", command, &e))?;
    loop {
        let finished = child.try_wait().ok().flatten();
        if finished.is_some() && !is_running() {
            return Ok(());
        }
        let refused = finished.is_some_and(|status| !status.success());
        if refused || Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Failed(format!(
                "{name} didn't close. Close it and try again."
            )));
        }
        thread::sleep(POLL);
    }
}
