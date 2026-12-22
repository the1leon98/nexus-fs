//! The Windows file engine of NEXUS FS.
//!
//! This crate owns everything that touches the filesystem directly: path normalization and
//! validation, volume detection, directory listing, metadata, reading, atomic writes,
//! handle-based rename and move, the recycle bin, BLAKE3 hashing, and change notifications.
//! It is the only crate that talks to the Windows filesystem directly.

#![allow(unsafe_code)]
// Unsafe code is allowed only in this crate (Windows API). Every unsafe block needs a // SAFETY: comment.
//  See docs/architecture/ARCHITECTURE.md, section 3.2.
#![cfg_attr(test, allow(clippy::unwrap_used))]

// The crash tests need a deliberate abort point inside `write_atomic`. A release build must never
// contain it (S5-07); `scripts/check.ps1` verifies both the guard and the absence from releases.
#[cfg(all(feature = "fault-injection", not(debug_assertions)))]
compile_error!("the fault-injection feature must not be enabled in a release build");

mod error;
mod handle;
mod hash;
mod location;
mod open;
mod ops;
pub mod path;
mod protect;
mod read;
mod recycle;
mod scope;
mod snapshot;
mod volume;
mod watch;
mod write;

pub use error::{FsError, InvalidPath, PathError};
pub use hash::{Blake3Hash, hash_bytes, hash_file};
pub use location::verify_folder_location;
pub use open::open_with_default_app;
pub use ops::{copy, copy_with, create_dir, move_entry, move_entry_with, rename};
pub use path::{NormalizedPath, PathKey, natural_cmp, natural_sort_key, validate_new_name};
pub use protect::{is_protected, is_protected_path, is_protected_path_with};
pub use read::{EntryKind, RawEntry, RawMetadata, ReadDir, ReadResult, read_dir, read_range, stat};
pub use recycle::recycle;
pub use scope::{Links, RootHandle, ScopedPath, canonical_dir, ensure_dir_exists, reparse_target};
pub use snapshot::{
    SnapshotFile, delete_snapshot_file, list_snapshot_files, restore_snapshot_atomic,
    snapshot_file_exists,
};
pub use volume::{FsType, VolumeInfo, list_volumes, volume_by_id, volume_for_path};
pub use watch::{DEBOUNCE, FsEvent, Watcher};
#[cfg(feature = "fault-injection")]
pub use write::write_atomic_with_crash;
pub use write::{TEMP_MARKER, WriteOutcome, cleanup_temp, write_atomic, write_new};
