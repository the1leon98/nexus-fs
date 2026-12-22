//! Location checks for NEXUS-owned folders (BUG-014).
//!
//! Windows can map a path that a process opens to a different real location, for example when a
//! packaged app writes below `%LOCALAPPDATA%` before the folder exists. This module walks from
//! the drive root with handles to decide whether a folder and an optional file below it really
//! lie at the expected location. User-created links in the parent folders of the folder are
//! followed; links at the folder itself or inside it count as a different location.

use std::fs::File;

use windows::Win32::Storage::FileSystem::VOLUME_NAME_DOS;

use crate::error::FsError;
use crate::handle;
use crate::path::{NormalizedPath, PathKey};
use crate::scope;

/// Windows itself gives up after 63 links.
const MAX_LINKS: usize = 32;

/// Resolved handle and the expected long path of the object it refers to.
struct Resolved {
    file: File,
    path: NormalizedPath,
}

/// Checks that `folder` and the optional relative `child` below it lie at the expected location.
///
/// `folder` is created when `create_missing` is true and it does not exist yet; such a new folder
/// is removed again while still empty when the check refuses its location. Links are followed
/// only in the parent folders above `folder`; `folder` itself and every component of `child` must
/// not be a link. An existing child is checked through its handle; a missing child counts as
/// located correctly because NEXUS creates it inside the checked folder.
///
/// Returns `Ok(false)` when Windows resolves a handle to a different location than the expected
/// path, and `Ok(true)` when both the folder and the existing child are at the expected location.
///
/// # Errors
/// Returns an I/O or path error when a handle cannot be opened or a link loop is detected.
pub fn verify_folder_location(
    folder: &NormalizedPath,
    child: Option<&str>,
    create_missing: bool,
) -> Result<bool, FsError> {
    verify_with(folder, child, create_missing, check_location)
}

/// Creates the folder when allowed, runs `check` and cleans up a folder that the check refused.
///
/// A folder that did not exist before and was just created here is removed again when it lies
/// elsewhere and is still empty. Otherwise a packaged app would keep seeing its redirected copy on
/// every later start, even after NEXUS FS created the real folder. Nothing that existed before is
/// ever removed, and a folder with content stays.
fn verify_with(
    folder: &NormalizedPath,
    child: Option<&str>,
    create_missing: bool,
    check: impl FnOnce(&NormalizedPath, Option<&str>) -> Result<bool, FsError>,
) -> Result<bool, FsError> {
    let existed = std::fs::exists(folder.to_win32_long())?;
    if !existed {
        if !create_missing {
            return Ok(true);
        }
        std::fs::create_dir_all(folder.to_win32_long())?;
    }
    let located = check(folder, child)?;
    if !located && !existed {
        // `remove_dir` only removes an empty folder; a failure leaves it as it is.
        let _ = std::fs::remove_dir(folder.to_win32_long());
    }
    Ok(located)
}

fn check_location(folder: &NormalizedPath, child: Option<&str>) -> Result<bool, FsError> {
    let mut followed = 0;
    let Some(resolved) = resolve_expected(folder, true, &mut followed)? else {
        return Ok(false);
    };
    let Some(child) = child else {
        return Ok(true);
    };

    // Validate the relative text before walking it component by component.
    NormalizedPath::join_relative(folder, child)?;
    let relative = child.replace('/', "\\");
    let mut handle = resolved.file;
    let mut expected = resolved.path.as_str().to_owned();
    for name in relative.split('\\').filter(|name| !name.is_empty()) {
        let next = match handle::open_child(&handle, name) {
            Ok(next) => next,
            Err(error) => {
                let error = FsError::from(error);
                if matches!(error, FsError::NotFound) {
                    return Ok(true);
                }
                return Err(error);
            }
        };
        if handle::attributes(&next)?.is_link() {
            return Ok(false);
        }
        let leaf = leaf_name(&next)?;
        append_leaf(&mut expected, &leaf);
        expected = NormalizedPath::parse(&expected)
            .map_err(FsError::from)?
            .as_str()
            .to_owned();
        handle = next;
    }

    let expected = NormalizedPath::parse(&expected).map_err(FsError::from)?;
    location_matches(&handle, &expected)
}

/// Opens `path` from the drive root and resolves user links in its parent folders.
///
/// Returns `None` when a link is not allowed or the handle resolves to a different location.
fn resolve_expected(
    path: &NormalizedPath,
    forbid_leaf_link: bool,
    followed: &mut usize,
) -> Result<Option<Resolved>, FsError> {
    if *followed > MAX_LINKS {
        return Err(FsError::LinkLoop);
    }
    let text = path.as_str();
    let root_text = format!("{}\\", &text[..2]);
    let root = NormalizedPath::parse(&root_text).map_err(FsError::from)?;
    let mut current = handle::open_absolute_dir(&root, false)?;
    let mut expected = root_text;
    let components: Vec<&str> = text[3..]
        .split('\\')
        .filter(|name| !name.is_empty())
        .collect();
    let last = components.len().saturating_sub(1);

    for (index, name) in components.iter().enumerate() {
        let child = handle::open_child(&current, name)?;
        let attributes = handle::attributes(&child)?;
        if attributes.is_link() {
            if forbid_leaf_link && index == last {
                return Ok(None);
            }
            *followed += 1;
            if *followed > MAX_LINKS {
                return Err(FsError::LinkLoop);
            }
            let Some(target_text) = handle::link_target(&child)? else {
                return Ok(None);
            };
            let folder = NormalizedPath::parse(&expected).map_err(FsError::from)?;
            let Ok(target) = scope::absolute_target(&folder, &target_text) else {
                return Ok(None);
            };
            let rest = components[index + 1..].join("\\");
            let combined = if rest.is_empty() {
                target
            } else {
                match NormalizedPath::join_relative(&target, &rest) {
                    Ok(combined) => combined,
                    Err(_) => return Ok(None),
                }
            };
            return resolve_expected(&combined, forbid_leaf_link, followed);
        }
        let leaf = leaf_name(&child)?;
        append_leaf(&mut expected, &leaf);
        expected = NormalizedPath::parse(&expected)
            .map_err(FsError::from)?
            .as_str()
            .to_owned();
        current = child;
    }

    let expected = NormalizedPath::parse(&expected).map_err(FsError::from)?;
    if !location_matches(&current, &expected)? {
        return Ok(None);
    }
    Ok(Some(Resolved {
        file: current,
        path: expected,
    }))
}

fn location_matches(file: &File, expected: &NormalizedPath) -> Result<bool, FsError> {
    let actual = display_path(file)?;
    Ok(PathKey::of(&actual) == PathKey::from(expected))
}

fn display_path(file: &File) -> Result<String, FsError> {
    let path = handle::final_path(file, VOLUME_NAME_DOS)?;
    Ok(path
        .strip_prefix(r"\\?\")
        .map_or(path.clone(), str::to_owned))
}

fn leaf_name(file: &File) -> Result<String, FsError> {
    let path = display_path(file)?;
    let name = path.rsplit('\\').next().unwrap_or_default();
    if name.is_empty() {
        return Ok(path);
    }
    Ok(name.to_owned())
}

fn append_leaf(expected: &mut String, leaf: &str) {
    if expected.ends_with('\\') {
        expected.push_str(leaf);
    } else {
        expected.push('\\');
        expected.push_str(leaf);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use tempfile::TempDir;

    use super::*;

    struct TempFolder {
        _temp: TempDir,
        base: PathBuf,
    }

    impl TempFolder {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let base = temp.path().to_path_buf();
            Self { _temp: temp, base }
        }

        fn normalized(&self, path: &Path) -> NormalizedPath {
            NormalizedPath::parse(path.to_str().unwrap()).unwrap()
        }
    }

    fn junction(link: &Path, target: &Path) {
        let output = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(output.status.success(), "mklink: {output:?}");
    }

    #[test]
    fn a_normal_new_folder_is_at_the_expected_location() {
        let temp = TempFolder::new();
        let folder = temp.base.join("data");
        let normalized = temp.normalized(&folder);

        assert!(verify_folder_location(&normalized, Some(r"database\nexus.db"), true).unwrap());
        assert!(folder.is_dir());

        fs::create_dir(folder.join("database")).unwrap();
        fs::write(folder.join("database").join("nexus.db"), "db").unwrap();
        assert!(verify_folder_location(&normalized, Some(r"database\nexus.db"), true).unwrap());
    }

    #[test]
    fn case_and_short_names_are_not_a_deviation() {
        let temp = TempFolder::new();
        let folder = temp.base.join("MixedCaseFolder");
        fs::create_dir(&folder).unwrap();
        let uppercase = NormalizedPath::parse(&folder.to_str().unwrap().to_uppercase()).unwrap();
        assert!(verify_folder_location(&uppercase, Some(r"database\nexus.db"), true).unwrap());

        // Ask Windows for the 8.3 spelling and check that it is accepted when the volume has one.
        let short = short_path(&folder);
        if PathKey::of(&short) != PathKey::of(folder.to_str().unwrap()) {
            let short_path = NormalizedPath::parse(&short).unwrap();
            assert!(
                verify_folder_location(&short_path, Some(r"database\nexus.db"), false).unwrap(),
                "{short}"
            );
        }
    }

    #[test]
    fn a_link_at_the_folder_itself_is_a_deviation() {
        let temp = TempFolder::new();
        let target = temp.base.join("elsewhere");
        let link = temp.base.join("data");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep.txt"), "keep").unwrap();
        junction(&link, &target);

        let normalized = temp.normalized(&link);
        assert!(!verify_folder_location(&normalized, Some(r"database\nexus.db"), true).unwrap());
        assert_eq!(fs::read_to_string(target.join("keep.txt")).unwrap(), "keep");
        assert!(!target.join("database").exists());
    }

    #[test]
    fn a_link_in_a_parent_folder_stays_allowed() {
        let temp = TempFolder::new();
        let target = temp.base.join("elsewhere");
        let parent_link = temp.base.join("via-link");
        fs::create_dir_all(target.join("data").join("database")).unwrap();
        fs::write(target.join("data").join("database").join("nexus.db"), "db").unwrap();
        junction(&parent_link, &target);

        let folder = parent_link.join("data");
        let normalized = temp.normalized(&folder);
        assert!(verify_folder_location(&normalized, Some(r"database\nexus.db"), false).unwrap());
    }

    #[test]
    fn a_link_inside_the_folder_is_a_deviation() {
        let temp = TempFolder::new();
        let data = temp.base.join("data");
        let target = temp.base.join("elsewhere");
        fs::create_dir(&data).unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(target.join("nexus.db"), "keep").unwrap();
        junction(&data.join("database"), &target);

        let normalized = temp.normalized(&data);
        assert!(!verify_folder_location(&normalized, Some(r"database\nexus.db"), true).unwrap());
        assert_eq!(fs::read_to_string(target.join("nexus.db")).unwrap(), "keep");
    }

    #[test]
    fn a_folder_created_by_the_check_is_removed_again_when_it_is_redirected() {
        // A packaged app sees a newly created folder in its package folder. The check must not
        // leave that empty folder behind, or the redirection would win on every later start.
        let temp = TempFolder::new();
        let folder = temp.base.join("data");
        let normalized = temp.normalized(&folder);

        let located = verify_with(&normalized, Some(r"database\nexus.db"), true, |_, _| {
            Ok(false)
        })
        .unwrap();
        assert!(!located);
        assert!(!folder.exists());
    }

    #[test]
    fn an_existing_or_filled_folder_is_never_removed() {
        let temp = TempFolder::new();
        let existing = temp.base.join("existing");
        fs::create_dir(&existing).unwrap();
        let normalized = temp.normalized(&existing);
        assert!(!verify_with(&normalized, None, true, |_, _| Ok(false)).unwrap());
        assert!(existing.is_dir());

        let filled = temp.base.join("filled");
        let normalized = temp.normalized(&filled);
        let located = verify_with(&normalized, None, true, |_, _| {
            fs::write(filled.join("other.txt"), "keep").unwrap();
            Ok(false)
        })
        .unwrap();
        assert!(!located);
        assert_eq!(
            fs::read_to_string(filled.join("other.txt")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn a_missing_folder_is_not_created_when_creation_is_disabled() {
        let temp = TempFolder::new();
        let folder = temp.base.join("missing");
        let normalized = temp.normalized(&folder);

        assert!(verify_folder_location(&normalized, Some(r"database\nexus.db"), false).unwrap());
        assert!(!folder.exists());
    }

    fn short_path(path: &Path) -> String {
        use windows::Win32::Storage::FileSystem::GetShortPathNameW;
        use windows::core::PCWSTR;

        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut buffer = vec![0_u16; 1024];
        // SAFETY: both pointers refer to live buffers; the input is NUL-terminated and the output
        // buffer length is passed in UTF-16 units.
        let length = unsafe { GetShortPathNameW(PCWSTR(wide.as_ptr()), Some(&mut buffer)) };
        assert!(length > 0 && (length as usize) < buffer.len());
        String::from_utf16(&buffer[..length as usize]).unwrap()
    }
}
