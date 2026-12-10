use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Startup, IShellLinkW, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{Interface, PCWSTR, w};

const LINK_NAME: &str = "VietKey HMD.lnk";
pub(super) const BACKGROUND_ARG: &str = "--startup";

pub(super) fn enabled() -> io::Result<bool> {
    shortcut_path()?.try_exists()
}

pub(super) fn toggle() -> io::Result<()> {
    let path = shortcut_path()?;
    if path.try_exists()? {
        remove_shortcut(&path)
    } else {
        create_shortcut(&path, &std::env::current_exe()?)
    }
}

fn shortcut_path() -> io::Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DONT_VERIFY, None)
            .map_err(io::Error::other)?;
        let folder = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(PathBuf::from(folder).join(LINK_NAME))
    }
}

struct Apartment;

impl Apartment {
    fn initialize() -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn create_shortcut(path: &Path, executable: &Path) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    save_shortcut(path, executable).map_err(io::Error::other)
}

fn save_shortcut(path: &Path, executable: &Path) -> windows::core::Result<()> {
    let _apartment = Apartment::initialize()?;
    let target = wide_path(executable);
    let link_path = wide_path(path);
    let arguments: Vec<u16> = BACKGROUND_ARG.encode_utf16().chain([0]).collect();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(target.as_ptr()))?;
        link.SetArguments(PCWSTR(arguments.as_ptr()))?;
        link.SetDescription(w!("VietKey HMD"))?;
        if let Some(folder) = executable.parent() {
            link.SetWorkingDirectory(PCWSTR(wide_path(folder).as_ptr()))?;
        }
        link.cast::<IPersistFile>()?
            .Save(PCWSTR(link_path.as_ptr()), true)
    }
}

fn remove_shortcut(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::STGM_READ;

    #[test]
    fn creates_and_removes_a_windows_startup_shortcut() {
        let folder = std::env::temp_dir().join(format!("VietKey HMD test {}", std::process::id()));
        let path = folder.join(LINK_NAME);
        let executable = std::env::current_exe().unwrap();
        create_shortcut(&path, &executable).unwrap();
        let _apartment = Apartment::initialize().unwrap();
        let mut arguments = [0u16; 32];
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.cast::<IPersistFile>()
                .unwrap()
                .Load(PCWSTR(wide_path(&path).as_ptr()), STGM_READ)
                .unwrap();
            link.GetArguments(&mut arguments).unwrap();
        }
        let length = arguments.iter().position(|&ch| ch == 0).unwrap();
        assert_eq!(
            String::from_utf16(&arguments[..length]).unwrap(),
            BACKGROUND_ARG
        );
        remove_shortcut(&path).unwrap();
        assert!(!path.try_exists().unwrap());
        std::fs::remove_dir(folder).unwrap();
    }
}
