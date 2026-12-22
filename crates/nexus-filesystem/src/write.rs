//! Atomic writes and temp-file cleanup inside a checked folder (SECURITY.md 5).
//!
//! Content is always written to `<name>.nexus-tmp-<random>` in the same folder and then renamed
//! over the target. Between the check and the rename only handles are used, never a path text
//! (SECURITY.md 4.2, D-132). The temp file name makes the crash cleanup possible; it is the only
//! place besides snapshots where NEXUS deletes a file itself.

use std::fs::File;
use std::io::{self, Write};
use std::os::windows::fs::FileExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_WRITE_DATA,
};

use crate::error::FsError;
use crate::handle;
use crate::path::validate_new_name;
use crate::read::{EntryKind, read_dir};
use crate::scope::ScopedPath;
use crate::{Blake3Hash, hash_bytes};

/// Suffix that marks a file as NEXUS's own temp file.
pub const TEMP_MARKER: &str = ".nexus-tmp-";

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// Result of [`write_atomic`] and [`write_new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteOutcome {
    /// Whether the target already existed.
    pub replaced: bool,
    /// BLAKE3 hash of the new content.
    pub hash: Blake3Hash,
    /// Number of bytes written.
    pub size: u64,
}

/// Replaces or creates `name` in `dir` atomically.
///
/// The folder must have been resolved before; the target is checked on the folder handle and the
/// rename happens through handles, so a later change of the folder path cannot redirect it.
///
/// # Errors
/// Returns [`FsError::ReparsePointDenied`] for a link in the folder or as the target,
/// [`FsError::NotAFile`] when the target is a folder, and [`FsError::AlreadyExists`] through the
/// operating system when a temp file cannot be created.
pub fn write_atomic(dir: &ScopedPath, name: &str, bytes: &[u8]) -> Result<WriteOutcome, FsError> {
    write_atomic_inner(dir, name, bytes, true, false)
}

/// Creates `name` in `dir` atomically and never replaces an existing entry.
///
/// Content is written to a temp file and renamed into place through handles, like
/// [`write_atomic`], but the rename never replaces an existing target. A target that exists
/// before the write, or appears before the rename, yields [`FsError::AlreadyExists`] and keeps
/// its content.
///
/// # Errors
/// Returns [`FsError::AlreadyExists`] when `name` is already taken by a file or folder,
/// [`FsError::ReparsePointDenied`] for a link in the folder or as the target, and path errors
/// for an invalid name.
pub fn write_new(dir: &ScopedPath, name: &str, bytes: &[u8]) -> Result<WriteOutcome, FsError> {
    write_atomic_inner(dir, name, bytes, false, false)
}

/// Writes like [`write_atomic`] but stops after the temp file and before the rename.
///
/// Only compiled with the `fault-injection` feature and never in a release build. The original
/// stays intact and the temp file remains for the startup cleanup (REC-03, S5-07).
///
/// # Errors
/// Returns [`FsError::Injected`] after the temp file was written.
#[cfg(feature = "fault-injection")]
pub fn write_atomic_with_crash(
    dir: &ScopedPath,
    name: &str,
    bytes: &[u8],
) -> Result<WriteOutcome, FsError> {
    write_atomic_inner(dir, name, bytes, true, true)
}

fn write_atomic_inner(
    dir: &ScopedPath,
    name: &str,
    bytes: &[u8],
    allow_replace: bool,
    #[cfg(feature = "fault-injection")] crash: bool,
    #[cfg(not(feature = "fault-injection"))] _crash: bool,
) -> Result<WriteOutcome, FsError> {
    ensure_dir(dir)?;
    validate_new_name(name)?;
    let replaced = match existing_target(dir, name) {
        Ok(None) => false,
        Ok(Some(())) if allow_replace => true,
        Ok(Some(())) => return Err(FsError::AlreadyExists),
        Err(FsError::NotAFile) if allow_replace => return Err(FsError::NotAFile),
        Err(FsError::NotAFile) => return Err(FsError::AlreadyExists),
        Err(error) => return Err(error),
    };
    let parent = writable_dir(dir)?;
    let (temp, _) = write_temp(dir, name, bytes)?;
    #[cfg(feature = "fault-injection")]
    if crash {
        return Err(FsError::Injected);
    }
    if let Err(error) = handle::rename_entry(&temp, &parent, name, replaced) {
        // The temp file is ours: remove it on every ordinary error (D-109, D-142).
        let _ = handle::delete_entry(&temp);
        return Err(error.into());
    }
    Ok(WriteOutcome {
        replaced,
        hash: hash_bytes(bytes),
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
    })
}

/// Copies the content of `source` into a new file `name` in `dir`, atomically.
///
/// Used by [`crate::ops::copy`]; the source handle stays at the caller.
///
/// # Errors
/// Same as [`write_atomic`], plus read errors of the source.
pub(crate) fn copy_file_atomic(
    source: &File,
    dir: &ScopedPath,
    name: &str,
    replace: bool,
) -> Result<u64, FsError> {
    ensure_dir(dir)?;
    validate_new_name(name)?;
    let taken = existing_target(dir, name)?.is_some();
    if taken && !replace {
        return Err(FsError::AlreadyExists);
    }
    let parent = writable_dir(dir)?;
    let (mut temp, _) = create_temp(dir, name)?;
    let copied = stream_into(source, &mut temp);
    let copied = match copied {
        Ok(copied) => copied,
        Err(error) => {
            let _ = handle::delete_entry(&temp);
            return Err(error.into());
        }
    };
    if let Err(error) = handle::rename_entry(&temp, &parent, name, taken) {
        let _ = handle::delete_entry(&temp);
        return Err(error.into());
    }
    Ok(copied)
}

/// Returns the state of an existing target inside `dir`, or `None` if the name is free.
///
/// Links are refused because writing through them would leave the root.
pub(crate) fn existing_target(dir: &ScopedPath, name: &str) -> Result<Option<()>, FsError> {
    match handle::open_child(dir.file(), name) {
        Ok(file) => {
            let attributes = handle::attributes(&file)?;
            if attributes.is_link() {
                return Err(FsError::ReparsePointDenied);
            }
            if attributes.is_dir() {
                return Err(FsError::NotAFile);
            }
            Ok(Some(()))
        }
        Err(error) => match FsError::from(error) {
            FsError::NotFound => Ok(None),
            other => Err(other),
        },
    }
}

/// Checks that a resolved path is a real folder and not a link.
pub(crate) fn ensure_dir(dir: &ScopedPath) -> Result<(), FsError> {
    let attributes = handle::attributes(dir.file())?;
    if attributes.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    if !attributes.is_dir() {
        return Err(FsError::NotADirectory);
    }
    Ok(())
}

/// Rejects an entry that is a link, so moving or renaming never follows one.
pub(crate) fn ensure_not_link(entry: &ScopedPath) -> Result<(), FsError> {
    if handle::attributes(entry.file())?.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    Ok(())
}

/// Opens the folder again with the rights that creating and renaming children needs.
pub(crate) fn writable_dir(dir: &ScopedPath) -> Result<File, FsError> {
    ensure_dir(dir)?;
    Ok(handle::reopen(
        dir.file(),
        FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY,
        handle::SHARE_ALL,
    )?)
}

/// Removes NEXUS temp files older than `older_than` from `dir`.
///
/// Called by the crash recovery (S5-07). Only files whose name contains [`TEMP_MARKER`] are
/// touched, and links are never deleted.
///
/// # Errors
/// Fails if the folder cannot be listed. A file that cannot be removed stops the cleanup.
pub fn cleanup_temp(dir: &ScopedPath, older_than: Duration) -> Result<usize, FsError> {
    ensure_dir(dir)?;
    let now = now_ms();
    let age = i64::try_from(older_than.as_millis()).unwrap_or(i64::MAX);
    let mut removed = 0;
    for entry in read_dir(dir)? {
        let entry = entry?;
        if !is_own_temp_name(&entry.name)
            || entry.kind != EntryKind::File
            || now.saturating_sub(entry.modified_at) < age
        {
            continue;
        }
        let child = handle::open_child(dir.file(), &entry.name)?;
        if handle::attributes(&child)?.is_link() {
            continue;
        }
        let child = handle::reopen(&child, DELETE, handle::SHARE_ALL)?;
        handle::delete_entry(&child)?;
        removed += 1;
    }
    Ok(removed)
}

/// Returns whether `name` has exactly the shape `<name>.nexus-tmp-<pid>-<counter>` that
/// [`create_temp`] produces. A user file that merely contains the marker is never touched.
fn is_own_temp_name(name: &str) -> bool {
    let Some(position) = name.rfind(TEMP_MARKER) else {
        return false;
    };
    if position == 0 {
        return false;
    }
    let Some((pid, counter)) = name[position + TEMP_MARKER.len()..].split_once('-') else {
        return false;
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    digits(pid) && digits(counter)
}

fn write_temp(dir: &ScopedPath, name: &str, bytes: &[u8]) -> Result<(File, String), FsError> {
    let (mut temp, temp_name) = create_temp(dir, name)?;
    if let Err(error) = temp
        .write_all(bytes)
        .and_then(|()| temp.flush())
        .and_then(|()| handle::flush_file(&temp))
    {
        let _ = handle::delete_entry(&temp);
        return Err(error.into());
    }
    Ok((temp, temp_name))
}

fn create_temp(dir: &ScopedPath, name: &str) -> Result<(File, String), FsError> {
    let parent = writable_dir(dir)?;
    let temp_name = format!(
        "{name}{TEMP_MARKER}{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    );
    let temp = handle::create_child(&parent, &temp_name, FILE_WRITE_DATA | DELETE, false)?;
    Ok((temp, temp_name))
}

fn stream_into(source: &File, target: &mut File) -> io::Result<u64> {
    let mut buffer = vec![0u8; 64 * 1024];
    let mut offset = 0u64;
    loop {
        let read = source.seek_read(&mut buffer, offset)?;
        if read == 0 {
            break;
        }
        target.write_all(&buffer[..read])?;
        offset = offset.saturating_add(u64::try_from(read).unwrap_or(0));
    }
    target.flush()?;
    handle::flush_file(target)?;
    Ok(offset)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

/// Builds the path of a child that was just created inside a checked folder.
pub(crate) fn child_path(dir: &ScopedPath, name: &str) -> Result<crate::NormalizedPath, FsError> {
    crate::NormalizedPath::join_relative(dir.path(), name).map_err(Into::into)
}

/// Creates a `ScopedPath` for a child that was created through the folder handle.
pub(crate) fn child(dir: &ScopedPath, name: &str, file: File) -> Result<ScopedPath, FsError> {
    let path = child_path(dir, name)?;
    Ok(ScopedPath::from_handle(file, path))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::{Links, RootHandle, canonical_dir};

    /// A crash between the temp write and the rename must keep the old content and leave a temp
    /// file that the recovery can remove.
    #[test]
    fn a_crash_after_the_temp_write_keeps_the_original() {
        let temp = tempfile::tempdir().unwrap();
        let base =
            canonical_dir(&crate::NormalizedPath::parse(temp.path().to_str().unwrap()).unwrap())
                .unwrap();
        let folder = PathBuf::from(base.as_str());
        std::fs::write(folder.join("file.txt"), b"OLD").unwrap();
        let root = RootHandle::open(&base).unwrap();
        let dir = root.scope("", Links::Deny).unwrap();

        std::fs::write(folder.join("new.txt"), b"OLD").unwrap();
        write_atomic(&dir, "new.txt", b"NEW").unwrap();
        assert_eq!(std::fs::read(folder.join("new.txt")).unwrap(), b"NEW");

        // Write the temp file and drop the handle without renaming it.
        let (temp_file, temp_name) = write_temp(&dir, "new.txt", b"LOST").unwrap();
        drop(temp_file);
        assert_eq!(std::fs::read(folder.join("new.txt")).unwrap(), b"NEW");
        assert!(folder.join(&temp_name).exists());

        assert_eq!(cleanup_temp(&dir, Duration::ZERO).unwrap(), 1);
        assert!(!folder.join(&temp_name).exists());
        assert_eq!(std::fs::read(folder.join("new.txt")).unwrap(), b"NEW");
    }

    /// `write_new` creates a file once and keeps any existing file, folder or link untouched.
    #[test]
    fn write_new_creates_once_and_never_replaces() {
        let temp = tempfile::tempdir().unwrap();
        let base =
            canonical_dir(&crate::NormalizedPath::parse(temp.path().to_str().unwrap()).unwrap())
                .unwrap();
        let folder = PathBuf::from(base.as_str());
        let root = RootHandle::open(&base).unwrap();
        let dir = root.scope("", Links::Deny).unwrap();

        let created = write_new(&dir, "new.txt", b"FIRST").unwrap();
        assert!(!created.replaced);
        assert_eq!(created.hash, crate::hash_bytes(b"FIRST"));
        assert_eq!(std::fs::read(folder.join("new.txt")).unwrap(), b"FIRST");

        let error = write_new(&dir, "new.txt", b"SECOND").unwrap_err();
        assert!(matches!(error, FsError::AlreadyExists), "{error:?}");
        assert_eq!(std::fs::read(folder.join("new.txt")).unwrap(), b"FIRST");

        std::fs::create_dir(folder.join("sub")).unwrap();
        let error = write_new(&dir, "sub", b"X").unwrap_err();
        assert!(matches!(error, FsError::AlreadyExists), "{error:?}");
        assert!(folder.join("sub").is_dir());

        let names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().all(|name| !name.contains(TEMP_MARKER)),
            "{names:?}"
        );
    }

    /// A target that appears between the check and the rename of `write_new` is never replaced:
    /// the rename without the replace flag fails with `AlreadyExists` and the content stays.
    #[test]
    fn rename_without_replace_keeps_a_target_that_appeared_after_the_check() {
        let temp = tempfile::tempdir().unwrap();
        let base =
            canonical_dir(&crate::NormalizedPath::parse(temp.path().to_str().unwrap()).unwrap())
                .unwrap();
        let folder = PathBuf::from(base.as_str());
        let root = RootHandle::open(&base).unwrap();
        let dir = root.scope("", Links::Deny).unwrap();

        assert!(existing_target(&dir, "late.txt").unwrap().is_none());
        let parent = writable_dir(&dir).unwrap();
        let (temp_file, _) = write_temp(&dir, "late.txt", b"NEXUS").unwrap();
        std::fs::write(folder.join("late.txt"), b"USER").unwrap();

        let error: FsError = handle::rename_entry(&temp_file, &parent, "late.txt", false)
            .unwrap_err()
            .into();
        assert!(matches!(error, FsError::AlreadyExists), "{error:?}");
        assert_eq!(std::fs::read(folder.join("late.txt")).unwrap(), b"USER");
        handle::delete_entry(&temp_file).unwrap();
    }

    /// A user file that only contains the marker in its name is not a NEXUS temp file and must
    /// never be deleted by the cleanup (D-142).
    #[test]
    fn cleanup_keeps_user_files_that_only_contain_the_marker() {
        let temp = tempfile::tempdir().unwrap();
        let base =
            canonical_dir(&crate::NormalizedPath::parse(temp.path().to_str().unwrap()).unwrap())
                .unwrap();
        let folder = PathBuf::from(base.as_str());
        for name in [
            "report.nexus-tmp-final.txt",
            "a.nexus-tmp-1-2.txt",
            ".nexus-tmp-1-2",
            "b.nexus-tmp-1-",
            "c.nexus-tmp--2",
        ] {
            std::fs::write(folder.join(name), b"USER").unwrap();
        }
        std::fs::write(folder.join("d.txt.nexus-tmp-42-7"), b"OURS").unwrap();
        let root = RootHandle::open(&base).unwrap();
        let dir = root.scope("", Links::Deny).unwrap();

        assert_eq!(cleanup_temp(&dir, Duration::ZERO).unwrap(), 1);
        assert!(!folder.join("d.txt.nexus-tmp-42-7").exists());
        for name in [
            "report.nexus-tmp-final.txt",
            "a.nexus-tmp-1-2.txt",
            ".nexus-tmp-1-2",
            "b.nexus-tmp-1-",
            "c.nexus-tmp--2",
        ] {
            assert!(folder.join(name).exists(), "{name} must stay");
        }
    }
}
