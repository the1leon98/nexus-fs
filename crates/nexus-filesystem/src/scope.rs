//! Resolution of paths against a storage root (SECURITY.md 4.2).
//!
//! A [`ScopedPath`] can only be created here. It holds an open handle to an object that was inside
//! an allowed root when it was resolved, and all operations work on that handle.

use std::collections::VecDeque;
use std::fs::File;
use std::io;

use windows::Win32::Storage::FileSystem::{VOLUME_NAME_DOS, VOLUME_NAME_GUID};

use crate::error::{FsError, PathError};
use crate::handle;
use crate::path::{NormalizedPath, PathKey};

/// Windows itself gives up after 63 links.
const MAX_LINKS: usize = 32;

/// How links (junctions and symlinks) in a path are treated.
#[derive(Debug, Clone, Copy)]
pub enum Links<'a> {
    /// Every link is an error. Always use this for writing.
    Deny,
    /// Links are followed if their target is inside the same root or one of the given roots. Pass
    /// only roots for which the caller has the same permission.
    FollowInto(&'a [&'a RootHandle]),
}

/// An open storage root.
#[derive(Debug)]
pub struct RootHandle {
    dir: File,
    path: NormalizedPath,
}

impl RootHandle {
    /// Opens the folder of a storage root.
    ///
    /// The path must be free of links; use [`canonical_dir`] when a root is added. Otherwise
    /// somebody could redirect a whole root by replacing one of its folders.
    ///
    /// # Errors
    /// Returns [`FsError::ReparsePointDenied`] if the path leads through a link, and
    /// [`FsError::NotADirectory`] if it is a file.
    pub fn open(path: &NormalizedPath) -> Result<Self, FsError> {
        let dir = handle::open_absolute_dir(path, false)?;
        let attributes = handle::attributes(&dir)?;
        if attributes.is_link() {
            return Err(FsError::ReparsePointDenied);
        }
        if !attributes.is_dir() {
            return Err(FsError::NotADirectory);
        }
        if PathKey::from(&current_path(&dir)?) != PathKey::from(path) {
            return Err(FsError::ReparsePointDenied);
        }
        Ok(Self {
            dir,
            path: path.clone(),
        })
    }

    /// Returns the path with which the root was opened.
    #[must_use]
    pub const fn path(&self) -> &NormalizedPath {
        &self.path
    }

    /// Resolves a path relative to the root. An empty path is the root itself.
    ///
    /// Every component is opened relative to the handle of its parent. Nothing outside of the
    /// allowed roots is ever opened, not even to find out where a link leads.
    ///
    /// # Errors
    /// Returns [`PathError::OutsideRoot`] if the path or a followed link leaves the allowed roots,
    /// and [`FsError::ReparsePointDenied`] for links that must not be followed.
    pub fn scope(&self, relative: &str, links: Links<'_>) -> Result<ScopedPath, FsError> {
        self.resolve(relative, links, &mut |_| {})
    }

    /// Opens a direct child of an already resolved folder without following a link.
    ///
    /// The scanner uses this to read the metadata of every entry, including junctions and symlinks,
    /// without leaving the root. `parent` must have been resolved by this handle.
    ///
    /// # Errors
    /// Returns [`PathError::OutsideRoot`] if `parent` does not belong to this root, and
    /// [`FsError::NotFound`] if the name does not exist.
    pub fn child(&self, parent: &ScopedPath, name: &str) -> Result<ScopedPath, FsError> {
        if parent.path.relative_to(&self.path).is_none() {
            return Err(PathError::OutsideRoot.into());
        }
        // `open_child` uses `FILE_OPEN_REPARSE_POINT`, so a link is returned as itself.
        let file = handle::open_child(&parent.file, name)?;
        self.verify_contains(&file)?;
        Ok(ScopedPath {
            path: NormalizedPath::join_relative(&parent.path, name)?,
            file,
        })
    }

    /// `opened` is called after each component was opened and checked, and after the target of a link
    /// was read. Tests use it to change the
    /// disk at the worst possible moment.
    fn resolve(
        &self,
        relative: &str,
        links: Links<'_>,
        opened: &mut dyn FnMut(&str),
    ) -> Result<ScopedPath, FsError> {
        let target = NormalizedPath::join_relative(&self.path, relative)?;
        let mut root = self;
        let mut rest = components(&target, root)?;
        let mut position = root.start()?;
        let mut followed = 0;

        while let Some(name) = rest.pop_front() {
            if !handle::attributes(&position.file)?.is_dir() {
                return Err(FsError::NotADirectory);
            }
            let child = handle::open_child(&position.file, &name)?;
            let attributes = handle::attributes(&child)?;
            if !attributes.is_link() {
                position = ScopedPath {
                    path: NormalizedPath::join_relative(&position.path, &name)?,
                    file: child,
                };
                opened(&name);
                continue;
            }

            let Links::FollowInto(others) = links else {
                return Err(FsError::ReparsePointDenied);
            };
            followed += 1;
            if followed > MAX_LINKS {
                return Err(FsError::LinkLoop);
            }
            let Some(text) = handle::link_target(&child)? else {
                return Err(FsError::ReparsePointDenied);
            };
            opened(&name);
            let link_target = absolute_target(&position.path, &text)?;
            let remaining = Vec::from(rest).join("\\");
            let target = NormalizedPath::join_relative(&link_target, &remaining)?;
            // Start again from the root that contains the target, again without trusting links.
            root = std::iter::once(self)
                .chain(others.iter().copied())
                .find(|candidate| target.relative_to(&candidate.path).is_some())
                .ok_or(PathError::OutsideRoot)?;
            rest = components(&target, root)?;
            position = root.start()?;
        }

        root.verify_contains(&position.file)?;
        // The real spelling, with long names instead of 8.3 short names.
        position.path = current_path(&position.file)?;
        Ok(position)
    }

    fn start(&self) -> io::Result<ScopedPath> {
        Ok(ScopedPath {
            file: self.dir.try_clone()?,
            path: self.path.clone(),
        })
    }

    /// Second line of defence: asks Windows where the opened object really is.
    fn verify_contains(&self, file: &File) -> Result<(), FsError> {
        let mut root = PathKey::of(&handle::final_path(&self.dir, VOLUME_NAME_GUID)?).to_string();
        let path = PathKey::of(&handle::final_path(file, VOLUME_NAME_GUID)?).to_string();
        if path == root {
            return Ok(());
        }
        if !root.ends_with('\\') {
            root.push('\\');
        }
        if path.starts_with(&root) {
            Ok(())
        } else {
            Err(PathError::OutsideRoot.into())
        }
    }
}

/// An existing file or folder inside an allowed root, held open.
///
/// The handle neither prevents other programs from using the object nor from renaming it.
#[derive(Debug)]
pub struct ScopedPath {
    pub(crate) file: File,
    pub(crate) path: NormalizedPath,
}

impl ScopedPath {
    /// Combines an already checked handle with the path it had when it was resolved.
    ///
    /// The writer uses this for a child that it just created inside a checked folder; the handle
    /// was opened relative to that folder, so no link can be involved.
    pub(crate) fn from_handle(file: File, path: NormalizedPath) -> Self {
        Self { file, path }
    }

    /// Returns the absolute path at the time of the resolution, after following links.
    #[must_use]
    pub const fn path(&self) -> &NormalizedPath {
        &self.path
    }

    pub(crate) const fn file(&self) -> &File {
        &self.file
    }

    pub(crate) fn current_path(&self) -> Result<NormalizedPath, FsError> {
        current_path(&self.file)
    }
}

/// Returns where a junction or symlink points, without opening the target.
///
/// Returns `None` for regular files and folders, for reparse points that are not links (for
/// example OneDrive placeholders) and for damaged data. The text is for display only.
///
/// # Errors
/// Fails if the reparse data of a link cannot be read.
pub fn reparse_target(path: &ScopedPath) -> Result<Option<String>, FsError> {
    if !handle::attributes(path.file())?.is_link() {
        return Ok(None);
    }
    Ok(handle::link_target(path.file())?)
}

/// Resolves all links in the path of an existing folder.
///
/// Use it when a storage root is added, before anything is stored. This is the only function that
/// follows links without restriction, so the path must come from the user.
///
/// # Errors
/// Fails if the folder does not exist or is on a network drive.
pub fn canonical_dir(path: &NormalizedPath) -> Result<NormalizedPath, FsError> {
    let dir = handle::open_absolute_dir(path, true)?;
    if !handle::attributes(&dir)?.is_dir() {
        return Err(FsError::NotADirectory);
    }
    current_path(&dir)
}

/// Creates an absolute folder (and its parents) if it does not exist and opens it without links.
///
/// The caller uses this for folders that NEXUS owns, such as the snapshot store. The returned
/// handle is checked like a storage root: no component may be a link.
///
/// # Errors
/// Fails if a component is a file or a link, or if the folder cannot be created.
pub fn ensure_dir_exists(path: &NormalizedPath) -> Result<ScopedPath, FsError> {
    std::fs::create_dir_all(path.to_win32_long())?;
    let root = RootHandle::open(path)?;
    root.scope("", Links::Deny)
}

fn current_path(file: &File) -> Result<NormalizedPath, FsError> {
    let path = handle::final_path(file, VOLUME_NAME_DOS)?;
    Ok(NormalizedPath::parse(
        path.strip_prefix(r"\\?\").unwrap_or(&path),
    )?)
}

fn components(target: &NormalizedPath, root: &RootHandle) -> Result<VecDeque<String>, PathError> {
    let relative = target
        .relative_to(&root.path)
        .ok_or(PathError::OutsideRoot)?;
    Ok(relative
        .split('\\')
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect())
}

/// Combines the text stored in a link with the folder that contains the link.
///
/// Targets that are not on a local drive letter count as outside.
pub(crate) fn absolute_target(
    folder: &NormalizedPath,
    text: &str,
) -> Result<NormalizedPath, PathError> {
    let absolute = if let Some(path) = text.strip_prefix(r"\??\") {
        path.to_owned()
    } else if text.starts_with(r"\\") {
        return Err(PathError::OutsideRoot);
    } else if text.starts_with('\\') {
        format!("{}{text}", &folder.as_str()[..2])
    } else {
        format!("{folder}\\{text}")
    };
    NormalizedPath::parse(&absolute).map_err(|_| PathError::OutsideRoot)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;

    use super::*;
    use crate::handle::tests::convert_to_junction;
    use crate::read::{read_dir, read_range};

    /// `root\dir\file.txt` contains INSIDE, `outside\file.txt` contains OUTSIDE.
    struct Setup {
        dir: PathBuf,
        outside: PathBuf,
        root: RootHandle,
        // Last, so that the handle is closed before the folder is deleted.
        _temp: TempDir,
    }

    fn setup() -> Setup {
        let temp = tempfile::tempdir().unwrap();
        let base = canonical_dir(&normalized(temp.path())).unwrap();
        let base = PathBuf::from(base.as_str());
        let (root, outside) = (base.join("root"), base.join("outside"));
        let dir = root.join("dir");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(dir.join("file.txt"), "INSIDE").unwrap();
        fs::write(outside.join("file.txt"), "OUTSIDE").unwrap();
        Setup {
            _temp: temp,
            dir,
            outside,
            root: RootHandle::open(&normalized(&root)).unwrap(),
        }
    }

    fn normalized(path: &Path) -> NormalizedPath {
        NormalizedPath::parse(path.to_str().unwrap()).unwrap()
    }

    fn junction(link: &Path, target: &Path) {
        fs::create_dir(link).unwrap();
        convert_to_junction(link, target.to_str().unwrap());
    }

    fn content(path: &ScopedPath) -> String {
        String::from_utf8(read_range(path, 0, 100).unwrap().bytes).unwrap()
    }

    #[test]
    fn sec_15_folder_swapped_after_it_was_opened() {
        let s = setup();
        for links in [Links::Deny, Links::FollowInto(&[])] {
            let parked = s.dir.with_file_name("parked");
            let mut swapped = false;
            let path = s
                .root
                .resolve(r"dir\file.txt", links, &mut |name| {
                    if name == "dir" {
                        fs::rename(&s.dir, &parked).unwrap();
                        junction(&s.dir, &s.outside);
                        swapped = true;
                    }
                })
                .unwrap();
            assert!(swapped);
            // The junction is in place, but the handle still refers to the checked folder.
            assert_eq!(
                fs::read_to_string(s.dir.join("file.txt")).unwrap(),
                "OUTSIDE"
            );
            assert_eq!(content(&path), "INSIDE");
            fs::remove_dir(&s.dir).unwrap();
            drop(path);
            fs::rename(&parked, &s.dir).unwrap();
        }
    }

    #[test]
    fn sec_15_folder_turned_into_a_junction_after_it_was_opened() {
        let s = setup();
        for links in [Links::Deny, Links::FollowInto(&[])] {
            let empty = s.dir.with_file_name("empty");
            fs::create_dir(&empty).unwrap();
            let mut converted = false;
            let result = s.root.resolve(r"empty\file.txt", links, &mut |name| {
                if name == "empty" {
                    // Same folder, same handle, only now it is a link.
                    convert_to_junction(&empty, s.outside.to_str().unwrap());
                    converted = true;
                }
            });
            assert!(converted);
            assert_eq!(
                fs::read_to_string(empty.join("file.txt")).unwrap(),
                "OUTSIDE"
            );
            assert!(result.is_err(), "{result:?}");
            fs::remove_dir(&empty).unwrap();
        }
    }

    #[test]
    fn sec_15_file_moved_out_of_the_root_during_the_resolution() {
        let s = setup();
        let moved = s.outside.join("moved.txt");
        let result = s.root.resolve(r"dir\file.txt", Links::Deny, &mut |name| {
            if name == "file.txt" {
                fs::rename(s.dir.join("file.txt"), &moved).unwrap();
            }
        });
        assert!(
            matches!(result, Err(FsError::Path(PathError::OutsideRoot))),
            "{result:?}"
        );
    }

    #[test]
    fn sec_15_link_target_swapped_after_the_link_was_read() {
        let s = setup();
        let link = s.dir.with_file_name("link");
        junction(&link, &s.dir);
        let mut swapped = false;
        let result = s
            .root
            .resolve(r"link\file.txt", Links::FollowInto(&[]), &mut |name| {
                if name == "link" {
                    fs::rename(&s.dir, s.dir.with_file_name("parked")).unwrap();
                    junction(&s.dir, &s.outside);
                    swapped = true;
                }
            });
        assert!(swapped);
        assert_eq!(
            fs::read_to_string(link.join("file.txt")).unwrap(),
            "OUTSIDE"
        );
        assert!(
            matches!(result, Err(FsError::Path(PathError::OutsideRoot))),
            "{result:?}"
        );
    }

    #[test]
    fn sec_15_link_redirected_after_it_was_read() {
        let s = setup();
        let link = s.dir.with_file_name("link");
        junction(&link, &s.dir);
        let path = s
            .root
            .resolve(r"link\file.txt", Links::FollowInto(&[]), &mut |name| {
                if name == "link" {
                    fs::remove_dir(&link).unwrap();
                    junction(&link, &s.outside);
                }
            })
            .unwrap();
        assert_eq!(
            fs::read_to_string(link.join("file.txt")).unwrap(),
            "OUTSIDE"
        );
        assert_eq!(content(&path), "INSIDE");
    }

    #[test]
    fn sec_15_folder_turned_into_a_junction_is_not_listed() {
        let s = setup();
        let empty = s.dir.with_file_name("empty");
        fs::create_dir(&empty).unwrap();
        let path = s.root.scope("empty", Links::Deny).unwrap();
        convert_to_junction(&empty, s.outside.to_str().unwrap());
        assert_eq!(fs::read_dir(&empty).unwrap().count(), 1);
        let result = read_dir(&path);
        assert!(
            matches!(result, Err(FsError::ReparsePointDenied)),
            "{result:?}"
        );
    }

    #[test]
    fn resolved_file_stays_the_same_after_a_replacement() {
        let s = setup();
        let path = s.root.scope(r"dir\file.txt", Links::Deny).unwrap();
        fs::rename(s.dir.join("file.txt"), s.dir.join("old.txt")).unwrap();
        fs::write(s.dir.join("file.txt"), "REPLACED").unwrap();
        assert_eq!(content(&path), "INSIDE");
    }

    #[test]
    fn children_of_a_resolved_folder_are_opened_without_following_links() {
        let s = setup();
        let dir = s.root.scope("dir", Links::Deny).unwrap();
        let file = s.root.child(&dir, "file.txt").unwrap();
        assert_eq!(content(&file), "INSIDE");

        let link = s.dir.with_file_name("link");
        junction(&link, &s.dir);
        let link = s
            .root
            .child(&s.root.scope("", Links::Deny).unwrap(), "link")
            .unwrap();
        assert!(link.path().as_str().ends_with(r"\link"));
        assert_eq!(
            reparse_target(&link).unwrap(),
            Some(format!(r"\??\{}", s.dir.display()))
        );
        // The child handle is the link itself, not the folder behind it.
        assert!(crate::read::stat(&link).is_ok());
        assert!(s.root.child(&dir, r"..\outside").is_err());
        assert!(s.root.child(&dir, "file.txt\\x").is_err());
    }

    #[test]
    fn a_child_cannot_be_taken_from_another_root() {
        let s = setup();
        let other = s.root.scope("", Links::Deny).unwrap();
        let foreign = RootHandle::open(&normalized(s.dir.as_path())).unwrap();
        assert!(matches!(
            foreign.child(&other, "file.txt"),
            Err(FsError::Path(PathError::OutsideRoot))
        ));
    }

    #[test]
    fn link_targets_are_combined_with_their_folder() {
        let folder = NormalizedPath::parse(r"C:\a\b").unwrap();
        let target = |text: &str| absolute_target(&folder, text).map(|path| path.to_string());
        assert_eq!(target(r"\??\D:\x\").as_deref(), Ok(r"D:\x"));
        assert_eq!(target(r"..\c").as_deref(), Ok(r"C:\a\c"));
        assert_eq!(target("c").as_deref(), Ok(r"C:\a\b\c"));
        assert_eq!(target(r"\x").as_deref(), Ok(r"C:\x"));
        for outside in [
            r"\??\UNC\server\share",
            r"\\server\share",
            r"\??\Volume{00000000-0000-0000-0000-000000000001}\",
            r"\??\GLOBALROOT\Device\x",
            r"..\..\..\..\x",
            "",
        ] {
            let result = target(outside);
            if outside.is_empty() {
                assert_eq!(result.as_deref(), Ok(r"C:\a\b"));
            } else {
                assert_eq!(result, Err(PathError::OutsideRoot), "{outside:?}");
            }
        }
    }
}
