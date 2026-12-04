//! The Windows file engine of NEXUS FS.
//!
//! This crate owns everything that touches the filesystem directly: path normalization and
//! validation, volume detection, directory listing, metadata, reading, atomic writes,
//! handle-based rename and move, the recycle bin, BLAKE3 hashing, and change notifications.
//! It is the only crate that talks to the Windows filesystem directly.

#![allow(unsafe_code)] // Win32 APIs need unsafe; every unsafe block carries a // SAFETY: comment.
#![cfg_attr(test, allow(clippy::unwrap_used))]

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
