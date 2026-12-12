//! Snapshot files under the NEXUS data folder (D-108, S5-05).
//!
//! Snapshots are NEXUS-owned copies of file content before a change. They live only below
//! `<data folder>\safety\snapshots`; every function here opens that folder as a checked root and
//! never follows a link. Deleting is allowed only through [`delete_snapshot_file`], whose name
//! satisfies the guard in `scripts/check-no-delete.ps1`.

use std::io;

use windows::Win32::Storage::FileSystem::DELETE;

use crate::error::FsError;
use crate::handle;
use crate::hash::hash_file;
use crate::path::NormalizedPath;
use crate::read::{EntryKind, open_for_reading, stat};
use crate::scope::{Links, RootHandle, ScopedPath};
use crate::write::{self, WriteOutcome};

/// Opens a snapshot file below `base` without following a link.
fn open_snapshot(base: &NormalizedPath, relative: &str) -> Result<ScopedPath, FsError> {
    let root = RootHandle::open(base)?;
    root.scope(relative, Links::Deny)
}

/// Returns whether a snapshot file exists. A missing file is `false`, a link is an error.
///
/// # Errors
/// Fails if the base folder cannot be opened or the path contains a link.
pub fn snapshot_file_exists(base: &NormalizedPath, relative: &str) -> Result<bool, FsError> {
    match open_snapshot(base, relative) {
        Ok(snapshot) => Ok(stat(&snapshot)?.kind == EntryKind::File),
        Err(FsError::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Deletes one snapshot file below `base`.
///
/// The object must be a real file; links and folders are refused. Nothing outside `base` can be
/// reached because the path is resolved against the checked handle.
///
/// # Errors
/// Returns [`FsError::NotFound`] when the file is gone, [`FsError::ReparsePointDenied`] for a link
/// and [`FsError::NotAFile`] for a folder.
pub fn delete_snapshot_file(base: &NormalizedPath, relative: &str) -> Result<(), FsError> {
    let snapshot = open_snapshot(base, relative)?;
    let attributes = handle::attributes(snapshot.file())?;
    if attributes.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    if attributes.is_dir() {
        return Err(FsError::NotAFile);
    }
    let file = handle::reopen(snapshot.file(), DELETE, handle::SHARE_ALL)?;
    handle::delete_entry(&file)?;
    Ok(())
}

/// Restores a snapshot over `name` in `target_dir` atomically and verifies the result.
///
/// The target is replaced through the same temp-file write as [`crate::write_atomic`], so a crash
/// leaves either the old or the restored content. The hash of the snapshot and of the restored copy
/// must both equal `expected_hash` (REC-05).
///
/// # Errors
/// Returns [`FsError::NotAFile`] for a folder, [`FsError::ReparsePointDenied`] for a link, and an
/// I/O error when the snapshot content does not match `expected_hash`.
pub fn restore_snapshot_atomic(
    base: &NormalizedPath,
    relative: &str,
    target_dir: &ScopedPath,
    name: &str,
    expected_hash: &[u8],
) -> Result<WriteOutcome, FsError> {
    let snapshot = open_snapshot(base, relative)?;
    if stat(&snapshot)?.kind != EntryKind::File {
        return Err(FsError::NotAFile);
    }
    let source_hash = hash_file(&snapshot)?;
    if source_hash.as_bytes() != expected_hash {
        return Err(FsError::Io(io::Error::other(
            "the snapshot content does not match the recorded hash",
        )));
    }
    let (source, _) = open_for_reading(&snapshot)?;
    let replaced = write::existing_target(target_dir, name)?.is_some();
    let size = write::copy_file_atomic(&source, target_dir, name, true)?;
    let created = handle::open_child(target_dir.file(), name)?;
    let restored = write::child(target_dir, name, created)?;
    let restored_hash = hash_file(&restored)?;
    if restored_hash.as_bytes() != expected_hash {
        return Err(FsError::Io(io::Error::other(
            "the restored content does not match the recorded hash",
        )));
    }
    Ok(WriteOutcome {
        replaced,
        hash: restored_hash,
        size,
    })
}
