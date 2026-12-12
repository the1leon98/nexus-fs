//! Handle-based changes inside a checked folder: create, rename, move and copy.
//!
//! Every function works on [`ScopedPath`] values that were resolved by a [`crate::RootHandle`].
//! The parent folder is opened again with the rights that the change needs, and the change itself
//! uses that handle. A path text is only used for the bookkeeping inside [`ScopedPath`]; it is
//! never resolved again (SECURITY.md 4.2, SEC-15).

use windows::Win32::Storage::FileSystem::{DELETE, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY};

use crate::error::FsError;
use crate::handle;
use crate::path::validate_new_name;
use crate::read::{EntryKind, open_for_reading, read_dir, stat};
use crate::scope::{RootHandle, ScopedPath};
use crate::write::{self, child, ensure_dir, ensure_not_link, existing_target, writable_dir};

/// Creates a folder `name` inside `dir` and returns it open.
///
/// # Errors
/// Returns [`FsError::ReparsePointDenied`] for a link in the path,
/// [`FsError::AlreadyExists`] when the name is taken, and path errors for an invalid name.
pub fn create_dir(dir: &ScopedPath, name: &str) -> Result<ScopedPath, FsError> {
    ensure_dir(dir)?;
    validate_new_name(name)?;
    ensure_free(dir, name)?;
    let parent = writable_dir(dir)?;
    let created = handle::create_child(&parent, name, FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY, true)?;
    child(dir, name, created)
}

/// Gives `entry` a new name inside the same folder `dir`.
///
/// `entry` must be a direct child of `dir`; the check uses the stored paths and does not touch the
/// disk again.
///
/// # Errors
/// Returns [`FsError::NotAChild`] for a mismatched folder, [`FsError::AlreadyExists`] for a taken
/// name, and [`FsError::ReparsePointDenied`] for links.
pub fn rename(dir: &ScopedPath, entry: &ScopedPath, new_name: &str) -> Result<ScopedPath, FsError> {
    ensure_dir(dir)?;
    ensure_not_link(entry)?;
    ensure_direct_child(dir, entry)?;
    validate_new_name(new_name)?;
    ensure_free(dir, new_name)?;
    let parent = writable_dir(dir)?;
    let entry = handle::reopen(entry.file(), DELETE, handle::SHARE_ALL)?;
    handle::rename_entry(&entry, &parent, new_name, false)?;
    child(dir, new_name, entry)
}

/// Moves `entry` from `src_dir` into `dst_dir` and gives it `new_name`.
///
/// Both folders must lie in the same storage root; different volumes are refused with
/// [`FsError::CrossVolume`] (no copy-and-delete in v0.1).
///
/// # Errors
/// Returns [`FsError::CrossVolume`], [`FsError::AlreadyExists`], [`FsError::NotAChild`] and
/// [`FsError::ReparsePointDenied`] for links in the path or as the entry.
pub fn move_entry(
    src_dir: &ScopedPath,
    entry: &ScopedPath,
    dst_dir: &ScopedPath,
    new_name: &str,
) -> Result<ScopedPath, FsError> {
    move_entry_with(src_dir, entry, dst_dir, new_name, false)
}

/// Moves `entry` and optionally replaces an existing file `new_name` in `dst_dir`.
///
/// `replace` is only allowed for a file over a file; the caller takes a snapshot of the replaced
/// file before this runs (D-108, S5-05).
///
/// # Errors
/// Same as [`move_entry`].
pub fn move_entry_with(
    src_dir: &ScopedPath,
    entry: &ScopedPath,
    dst_dir: &ScopedPath,
    new_name: &str,
    replace: bool,
) -> Result<ScopedPath, FsError> {
    ensure_dir(src_dir)?;
    ensure_dir(dst_dir)?;
    ensure_not_link(entry)?;
    ensure_direct_child(src_dir, entry)?;
    validate_new_name(new_name)?;
    if handle::volume_serial(entry.file())? != handle::volume_serial(dst_dir.file())? {
        return Err(FsError::CrossVolume);
    }
    if replace {
        existing_target(dst_dir, new_name)?;
    } else {
        ensure_free(dst_dir, new_name)?;
    }
    let parent = writable_dir(dst_dir)?;
    let entry = handle::reopen(entry.file(), DELETE, handle::SHARE_ALL)?;
    handle::rename_entry(&entry, &parent, new_name, replace)?;
    child(dst_dir, new_name, entry)
}

/// Copies `src` into `dst_dir` under `name`.
///
/// A folder is copied recursively. More than `max_items` entries (files and folders together)
/// are refused with [`FsError::TooLarge`] before the next entry is created.
///
/// # Errors
/// Returns [`FsError::ReparsePointDenied`] for links in the source, [`FsError::AlreadyExists`] for
/// a taken name, and [`FsError::TooLarge`] above the limit.
pub fn copy(
    root: &RootHandle,
    src: &ScopedPath,
    dst_dir: &ScopedPath,
    name: &str,
    max_items: usize,
) -> Result<ScopedPath, FsError> {
    copy_with(root, src, dst_dir, name, max_items, false)
}

/// Copies `src` and optionally replaces an existing file `name` in `dst_dir`.
///
/// `replace` is only allowed for a file over a file; the caller takes a snapshot of the replaced
/// file before this runs (D-108, S5-05).
///
/// # Errors
/// Same as [`copy`].
pub fn copy_with(
    root: &RootHandle,
    src: &ScopedPath,
    dst_dir: &ScopedPath,
    name: &str,
    max_items: usize,
    replace: bool,
) -> Result<ScopedPath, FsError> {
    ensure_dir(dst_dir)?;
    validate_new_name(name)?;
    let mut count = 0;
    copy_entry(root, src, dst_dir, name, max_items, &mut count, replace)
}

fn copy_entry(
    root: &RootHandle,
    src: &ScopedPath,
    dst_dir: &ScopedPath,
    name: &str,
    max_items: usize,
    count: &mut usize,
    replace: bool,
) -> Result<ScopedPath, FsError> {
    if *count >= max_items {
        return Err(FsError::TooLarge);
    }
    let metadata = stat(src)?;
    match metadata.kind {
        EntryKind::File => {
            *count += 1;
            if replace {
                existing_target(dst_dir, name)?;
            } else {
                ensure_free(dst_dir, name)?;
            }
            let (source, _) = open_for_reading(src)?;
            write::copy_file_atomic(&source, dst_dir, name, replace)?;
            let created = handle::open_child(dst_dir.file(), name)?;
            child(dst_dir, name, created)
        }
        EntryKind::Dir => {
            *count += 1;
            let created_dir = create_dir(dst_dir, name)?;
            for entry in read_dir(src)? {
                let entry = entry?;
                if matches!(
                    entry.kind,
                    EntryKind::Symlink | EntryKind::Junction | EntryKind::ReparseOther
                ) {
                    return Err(FsError::ReparsePointDenied);
                }
                let child_src = root.child(src, &entry.name)?;
                copy_entry(
                    root,
                    &child_src,
                    &created_dir,
                    &entry.name,
                    max_items,
                    count,
                    false,
                )?;
            }
            Ok(created_dir)
        }
        EntryKind::Symlink | EntryKind::Junction | EntryKind::ReparseOther => {
            Err(FsError::ReparsePointDenied)
        }
    }
}

/// Checks that `entry` is a direct child of `dir` using the paths recorded when both were opened.
fn ensure_direct_child(dir: &ScopedPath, entry: &ScopedPath) -> Result<(), FsError> {
    let Some(relative) = entry.path().relative_to(dir.path()) else {
        return Err(FsError::NotAChild);
    };
    if relative.is_empty() || relative.contains('\\') {
        return Err(FsError::NotAChild);
    }
    Ok(())
}

/// Rejects a desired name that is already taken, including by a folder.
fn ensure_free(dir: &ScopedPath, name: &str) -> Result<(), FsError> {
    match existing_target(dir, name) {
        Ok(None) => Ok(()),
        Ok(Some(())) | Err(FsError::NotAFile) => Err(FsError::AlreadyExists),
        Err(error) => Err(error),
    }
}
