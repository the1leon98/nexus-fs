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

mod error;
mod handle;
mod hash;
mod open;
mod ops;
pub mod path;
mod read;
mod recycle;
mod scope;
mod snapshot;
mod volume;
mod watch;
mod write;

pub use error::{FsError, InvalidPath, PathError};
pub use hash::{Blake3Hash, hash_bytes, hash_file};
pub use open::open_with_default_app;
pub use ops::{copy, copy_with, create_dir, move_entry, move_entry_with, rename};
pub use path::{NormalizedPath, PathKey, natural_cmp, natural_sort_key, validate_new_name};
pub use read::{EntryKind, RawEntry, RawMetadata, ReadDir, ReadResult, read_dir, read_range, stat};
pub use recycle::recycle;
pub use scope::{Links, RootHandle, ScopedPath, canonical_dir, ensure_dir_exists, reparse_target};
pub use snapshot::{delete_snapshot_file, restore_snapshot_atomic, snapshot_file_exists};
pub use volume::{FsType, VolumeInfo, list_volumes, volume_by_id, volume_for_path};
pub use watch::{DEBOUNCE, FsEvent, Watcher};
pub use write::{TEMP_MARKER, WriteOutcome, cleanup_temp, write_atomic};
