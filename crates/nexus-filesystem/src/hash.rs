//! Content hashes.

use std::io::{self, Read};

use crate::error::FsError;
use crate::read::open_for_reading;
use crate::scope::ScopedPath;

/// BLAKE3 hash of a file (32 bytes).
pub type Blake3Hash = blake3::Hash;

const BUFFER_SIZE: usize = 64 * 1024;

/// Calculates the BLAKE3 hash of content that was already read.
#[must_use]
pub fn hash_bytes(bytes: &[u8]) -> Blake3Hash {
    blake3::hash(bytes)
}

/// Calculates the BLAKE3 hash of a file without loading it into memory.
///
/// # Errors
/// Fails like [`crate::read_range`].
pub fn hash_file(path: &ScopedPath) -> Result<Blake3Hash, FsError> {
    let (mut file, _) = open_for_reading(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0; BUFFER_SIZE];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hasher.finalize()),
            Ok(count) => {
                hasher.update(&buffer[..count]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
}
