//! The protection list for sensitive files (SECURITY.md 3).
//!
//! One implementation for every caller: writing (`files.create`, `files.edit`, `files.rename`,
//! `files.move`, `files.copy`) refuses these paths, content extraction skips them, and reading by an
//! agent reports `SENSITIVE_FILE` (SEC-18). The rules are case-insensitive, as on Windows.
//!
//! The list is a rule set, not a lock: an exception for a single file granted by a human is a
//! later feature and does not change this function.

use std::ffi::OsStr;

use crate::error::FsError;
use crate::handle;
use crate::scope::ScopedPath;

/// Whether the protection list covers an open file under **any** of its names (SEC-25).
///
/// NTFS files can have several names (hard links). A second name such as `public.txt` must not open
/// the content of `.env`, so all names of the file are checked, also those outside the storage
/// root. When the names cannot be listed completely, the file counts as protected.
///
/// # Errors
/// Fails if the open file cannot be queried.
pub fn is_protected(path: &ScopedPath) -> Result<bool, FsError> {
    if is_protected_path(path.path().as_str()) {
        return Ok(true);
    }
    let file = path.file();
    if handle::attributes(file)?.is_dir() {
        return Ok(false);
    }
    let count = handle::standard_info(file)?.NumberOfLinks;
    if count <= 1 {
        return Ok(false);
    }
    let current = path.current_path()?;
    let drive = current.as_str().get(..2).unwrap_or_default();
    let Ok(names) = handle::link_names(&current) else {
        return Ok(true);
    };
    let complete = usize::try_from(count).is_ok_and(|count| names.len() >= count);
    Ok(!complete
        || names
            .iter()
            .any(|name| is_protected_path(&format!("{drive}{name}"))))
}

/// Whether the protection list covers `path`.
///
/// This looks at the name only. For an existing file use [`is_protected`], which also covers hard
/// links.
///
/// `path` may be absolute (`C:\root\.env`) or relative to a storage root (`sub\.env`). `%APPDATA%`
/// comes from the environment, which is what a rule for local databases means.
#[must_use]
pub fn is_protected_path(path: &str) -> bool {
    is_protected_path_with(path, std::env::var_os("APPDATA").as_deref())
}

/// [`is_protected_path`] with an explicit `%APPDATA%` value.
///
/// Tests and callers that run without the user's environment pass the folder here instead of
/// reading it again.
#[must_use]
pub fn is_protected_path_with(path: &str, app_data: Option<&OsStr>) -> bool {
    // A leading separator makes the folder rules work for relative paths as well:
    // `User Data\Default` then contains `\user data\` like an absolute path does.
    let mut text = String::with_capacity(path.len() + 1);
    text.push('\\');
    text.push_str(&path.replace('/', "\\").to_ascii_lowercase());
    let name = text.rsplit('\\').next().unwrap_or(&text);
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);

    if name == ".env"
        || name.starts_with(".env.")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("credentials")
        || matches!(extension, "pem" | "key" | "pfx" | "p12" | "kdbx")
        || text.ends_with("\\.git\\config")
        || text.contains("\\user data\\")
        || text.contains("\\firefox\\profiles\\")
    {
        return true;
    }

    // A database below %APPDATA% belongs to another program and is never text or a user document.
    matches!(extension, "sqlite" | "db")
        && app_data.is_some_and(|folder| {
            let folder = folder
                .to_string_lossy()
                .replace('/', "\\")
                .to_ascii_lowercase();
            !folder.is_empty() && text.starts_with(&format!("\\{}", folder.trim_end_matches('\\')))
        })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::{is_protected_path, is_protected_path_with};

    const APPDATA: &str = r"C:\Users\tester\AppData\Roaming";

    fn app_data() -> Option<&'static OsStr> {
        Some(OsStr::new(APPDATA))
    }

    #[test]
    fn secret_files_are_protected() {
        for path in [
            r"C:\root\.env",
            r"C:\root\.env.local",
            r"C:\root\server.pem",
            r"C:\root\private.key",
            r"C:\root\id_rsa",
            r"C:\root\id_ed25519.pub",
            r"C:\root\credentials.json",
            r"C:\root\vault.kdbx",
            r"C:\root\backup.pfx",
            r"C:\root\backup.p12",
            r"C:\root\.git\config",
            r"C:\.git\config",
        ] {
            assert!(is_protected_path_with(path, None), "{path}");
        }
    }

    #[test]
    fn rules_work_for_relative_paths_too() {
        for path in [
            ".env",
            ".env.local",
            r"sub\server.pem",
            "PRIVATE.KEY",
            r"project\.git\config",
            r".git\config",
            r".GIT\CONFIG",
        ] {
            assert!(is_protected_path_with(path, None), "{path}");
        }
        for path in [
            "notes.txt",
            "environment.txt",
            "keyboard.keymap",
            r"config\settings.json",
        ] {
            assert!(!is_protected_path_with(path, None), "{path}");
        }
    }

    #[test]
    fn browser_profiles_are_protected() {
        for path in [
            r"C:\Users\tester\AppData\Local\Google\Chrome\User Data\Default\Login Data",
            r"C:\Users\tester\AppData\Roaming\Mozilla\Firefox\Profiles\x\cookies.txt",
            r"User Data\Default\History",
            r"firefox\profiles\x\places.sqlite",
        ] {
            assert!(is_protected_path_with(path, None), "{path}");
        }
        assert!(!is_protected_path_with(r"C:\root\user data.txt", None));
    }

    #[test]
    fn databases_below_appdata_are_protected() {
        for path in [
            r"C:\Users\tester\AppData\Roaming\Other\state.sqlite",
            r"C:\Users\tester\AppData\Roaming\Other\state.db",
        ] {
            assert!(is_protected_path_with(path, app_data()), "{path}");
        }
        // The same name elsewhere is a normal file, and without %APPDATA% no path can match it.
        assert!(!is_protected_path_with(r"C:\root\state.sqlite", app_data()));
        assert!(!is_protected_path_with(
            r"C:\Users\tester\AppData\Roaming\Other\state.sqlite",
            None
        ));
        assert!(!is_protected_path_with(r"C:\root\notes.txt", app_data()));
    }

    #[test]
    fn the_environment_value_is_used_by_default() {
        // A path that can never be covered keeps the default entry point honest without depending
        // on the %APPDATA% of the machine that runs the test.
        assert!(!is_protected_path(r"C:\root\notes.txt"));
        assert!(is_protected_path(r"C:\root\.env"));
    }
}
