use std::{
    env,
    ffi::OsString,
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
};

use windows_sys::{
    Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation},
    Win32::{
        Foundation::{ERROR_CANCELLED, INVALID_HANDLE_VALUE, UNICODE_STRING, WAIT_OBJECT_0},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{
                SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
                ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

use super::wide;
use crate::{Error, Result};

pub struct Running {
    pub program: PathBuf,
    process: OwnedHandle,
}

impl Running {
    pub fn arguments(&self) -> String {
        command_line(&self.process)
            .map(|line| after_program(&line).to_string())
            .unwrap_or_default()
    }
}

pub fn running_in(folder: &Path) -> Vec<Running> {
    let Ok(folder) = folder.canonicalize() else {
        return Vec::new();
    };
    let mut prefix = comparable(&folder);
    prefix.push('\\');
    process_ids()
        .into_iter()
        .filter_map(|id| {
            let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
            if process.is_null() {
                return None;
            }
            let process = unsafe { OwnedHandle::from_raw_handle(process) };
            let program = image_path(&process)?;
            comparable(&program)
                .starts_with(&prefix)
                .then_some(Running { program, process })
        })
        .collect()
}

pub fn run(program: &Path, arguments: &str) -> Result<u32> {
    let Some(process) = start(program, arguments)? else {
        return Err(Error::Failed(format!(
            "Windows didn't start {}.",
            program.display()
        )));
    };
    let mut code = 0;
    let handle = process.as_raw_handle();
    let finished = unsafe {
        WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(handle, &mut code) != 0
    };
    if finished {
        Ok(code)
    } else {
        Err(Error::io("wait for", program, &io::Error::last_os_error()))
    }
}

pub fn start(program: &Path, arguments: &str) -> Result<Option<OwnedHandle>> {
    let file = wide(program);
    let arguments = wide(arguments);
    let folder = env::home_dir().map(wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: file.as_ptr(),
        lpParameters: arguments.as_ptr(),
        lpDirectory: folder.as_ref().map_or(ptr::null(), |f| f.as_ptr()),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let e = io::Error::last_os_error();
        return Err(if e.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            Error::Cancelled
        } else {
            Error::io("start", program, &e)
        });
    }
    Ok((!info.hProcess.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(info.hProcess) }))
}

fn process_ids() -> Vec<u32> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ids = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while more != 0 {
        ids.push(entry.th32ProcessID);
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    ids
}

fn image_path(process: &OwnedHandle) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 32 * 1024];
    let mut length = buffer.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut length)
    };
    (ok != 0).then(|| OsString::from_wide(&buffer[..length as usize]).into())
}

fn command_line(process: &OwnedHandle) -> Option<String> {
    let mut buffer = vec![0u64; 9 * 1024];
    let status = unsafe {
        NtQueryInformationProcess(
            process.as_raw_handle(),
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * size_of::<u64>()) as u32,
            ptr::null_mut(),
        )
    };
    if status < 0 {
        return None;
    }
    let text = unsafe { buffer.as_ptr().cast::<UNICODE_STRING>().read() };
    if text.Buffer.is_null() {
        return None;
    }
    let units = unsafe { std::slice::from_raw_parts(text.Buffer, text.Length as usize / 2) };
    Some(String::from_utf16_lossy(units))
}

fn after_program(line: &str) -> &str {
    let rest = match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map_or("", |(_, rest)| rest),
        None => line.split_once([' ', '\t']).map_or("", |(_, rest)| rest),
    };
    rest.trim()
}

fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.trim_end_matches('\\').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_follow_the_program() {
        assert_eq!(
            after_program(r#""C:\a b\rhea.exe" --minimized"#),
            "--minimized"
        );
        assert_eq!(
            after_program(r#"C:\a\iris.exe  "C:\x y.png" -f"#),
            r#""C:\x y.png" -f"#
        );
        assert_eq!(after_program(r#""C:\a b\klio.exe""#), "");
        assert_eq!(after_program("klio.exe"), "");
    }

    #[test]
    fn finds_this_program() {
        let program = env::current_exe().unwrap();
        let found = running_in(program.parent().unwrap());
        let ours = comparable(&program.canonicalize().unwrap());
        assert!(found.iter().any(|r| comparable(&r.program) == ours));
    }

    #[test]
    fn reads_the_exit_code() {
        let cmd = PathBuf::from(env::var_os("ComSpec").unwrap());
        assert_eq!(run(&cmd, "/c exit 7").unwrap(), 7);
        assert!(run(Path::new(r"C:\no\such.exe"), "").is_err());
    }
}
