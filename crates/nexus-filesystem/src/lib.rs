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
pub mod path;
mod volume;

pub use error::{InvalidPath, PathError};
pub use path::{NormalizedPath, PathKey, validate_new_name};
pub use volume::{FsType, VolumeInfo, list_volumes, volume_for_path};
