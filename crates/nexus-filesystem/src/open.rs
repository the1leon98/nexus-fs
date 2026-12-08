//! Opening files with the program chosen by the user.

use std::mem::size_of;

use windows::Win32::Storage::FileSystem::FILE_READ_DATA;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    AssocIsDangerous, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use crate::error::{FsError, io_error};
use crate::handle::{self, SHARE_PINNED};
use crate::path::{NormalizedPath, PathKey, validate_new_name};
use crate::scope::ScopedPath;

/// Types that run code or redirect somewhere else when they are opened. Windows adds its own list
/// (`AssocIsDangerous`), which depends on the system.
const BLOCKED_EXTENSIONS: &[&str] = &[
    "appinstaller",
    "application",
    "appref-ms",
    "appx",
    "appxbundle",
    "bat",
    "chm",
    "cmd",
    "com",
    "cpl",
    "exe",
    "gadget",
    "hta",
    "inf",
    "jar",
    "js",
    "jse",
    "lnk",
    "msc",
    "msi",
    "msix",
    "msixbundle",
    "msp",
    "mst",
    "pif",
    "pl",
    "ps1",
    "ps1xml",
    "ps2",
    "psc1",
    "psd1",
    "psm1",
    "py",
    "pyc",
    "pyw",
    "pyz",
    "rb",
    "reg",
    "scf",
    "scr",
    "sct",
    "search-ms",
    "settingcontent-ms",
    "sh",
    "shb",
    "shs",
    "url",
    "vb",
    "vbe",
    "vbs",
    "website",
    "wsc",
    "wsf",
    "wsh",
    "xbap",
];

/// Opens a file with its default program.
///
/// If there is no program for the type, Windows asks the user to choose one. Programs, scripts,
/// shortcuts and similar types are refused.
///
/// Windows accepts only a path here,
/// not a handle. The file is therefore held in a way that nobody can rename or replace it until
/// the program has been started.
///
/// # Errors
/// Returns [`FsError::NotAllowed`] for blocked types and [`FsError::NotAFile`] for folders.
pub fn open_with_default_app(path: &ScopedPath) -> Result<(), FsError> {
    if handle::attributes(path.file())?.is_dir() {
        return Err(FsError::NotAFile);
    }
    let pinned = handle::reopen(path.file(), FILE_READ_DATA, SHARE_PINNED)?;
    if handle::attributes(&pinned)?.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    // From here on the path is stable. It must still be the one that was checked.
    let current = path.current_path()?;
    if PathKey::from(&current) != PathKey::from(path.path()) {
        return Err(FsError::NotFound);
    }
    check_allowed(&current)?;
    execute(&current)
}

fn check_allowed(path: &NormalizedPath) -> Result<(), FsError> {
    // Win32 removes dots and spaces at the end of a name and would open another file.
    let mut names = path.as_str()[3..].split('\\');
    if names.clone().any(|name| validate_new_name(name).is_err()) {
        return Err(FsError::NotAllowed);
    }
    let Some((_, extension)) = names.next_back().and_then(|name| name.rsplit_once('.')) else {
        return Ok(());
    };
    let blocked = BLOCKED_EXTENSIONS
        .iter()
        .any(|blocked| extension.eq_ignore_ascii_case(blocked));
    // SAFETY: The text is NUL-terminated and lives until the call returns.
    if blocked || unsafe { AssocIsDangerous(&HSTRING::from(format!(".{extension}"))) }.as_bool() {
        return Err(FsError::NotAllowed);
    }
    Ok(())
}

fn execute(path: &NormalizedPath) -> Result<(), FsError> {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: Balances the successful call below, on the same thread.
            unsafe { CoUninitialize() };
        }
    }

    // SAFETY: Plain flags. If the thread already uses another model, the call fails and must not
    // be balanced; the shell works in that case as well.
    let _com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .is_ok()
        .then_some(Com);
    let file = HSTRING::from(path.as_str());
    let mut info = SHELLEXECUTEINFOW {
        #[allow(clippy::cast_possible_truncation)] // 112 bytes.
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Return only after the program was started, and report errors instead of showing them.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: The structure is initialized, and its texts are NUL-terminated and live until the
    // call returns.
    unsafe { ShellExecuteExW(&raw mut info) }.map_err(|error| io_error(error).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(path: &str) -> bool {
        check_allowed(&NormalizedPath::parse(path).unwrap()).is_ok()
    }

    #[test]
    fn programs_scripts_and_shortcuts_are_blocked() {
        for extension in BLOCKED_EXTENSIONS {
            assert!(!allowed(&format!(r"C:\a\file.{extension}")), "{extension}");
            assert!(!allowed(&format!(
                r"C:\a\file.txt.{}",
                extension.to_uppercase()
            )));
        }
    }

    #[test]
    fn names_that_win32_would_change_are_blocked() {
        for path in [r"C:\file.exe.", r"C:\file.txt ", r"C:\folder.\file.txt"] {
            assert!(!allowed(path), "{path:?}");
        }
    }

    #[test]
    fn documents_are_allowed() {
        for path in [
            r"C:\a\file.txt",
            r"C:\a\photo.JPG",
            r"C:\a\README",
            r"C:\exe\x.pdf",
        ] {
            assert!(allowed(path), "{path:?}");
        }
    }
}
