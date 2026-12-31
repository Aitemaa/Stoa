use std::{path::PathBuf, ptr};

use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
};

use super::wide;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    CurrentUser,
    AllUsers,
}

impl Scope {
    pub fn flag(self) -> &'static str {
        match self {
            Self::CurrentUser => "/CURRENTUSER",
            Self::AllUsers => "/ALLUSERS",
        }
    }

    fn root(self) -> HKEY {
        match self {
            Self::CurrentUser => HKEY_CURRENT_USER,
            Self::AllUsers => HKEY_LOCAL_MACHINE,
        }
    }
}

#[derive(Debug)]
pub struct Entry {
    pub scope: Scope,
    pub version: String,
    pub folder: PathBuf,
    pub uninstaller: PathBuf,
}

impl Entry {
    pub fn find(app_id: &str) -> Option<Self> {
        Self::read(app_id, Scope::CurrentUser).or_else(|| Self::read(app_id, Scope::AllUsers))
    }

    pub fn read(app_id: &str, scope: Scope) -> Option<Self> {
        let key = format!(r"{UNINSTALL}\{app_id}_is1");
        let value = |name| text(scope.root(), &key, name);
        Some(Self {
            scope,
            version: value("DisplayVersion")?,
            folder: value("InstallLocation").unwrap_or_default().into(),
            uninstaller: value("UninstallString")
                .unwrap_or_default()
                .trim_matches('"')
                .into(),
        })
    }
}

fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 2048];
    let mut bytes = size_of_val(&buffer) as u32;
    let (key, name) = (wide(key), wide(name));
    let status = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let length = (bytes as usize / 2).checked_sub(1)?;
    (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length]))
}
