//! Content extraction for text search (DATABASE.md 6.5 and 6.6, S3-06).
//!
//! Only small files are read, never binary data, never protected files and never OneDrive
//! placeholders whose content is not on the disk. The extractor stores the text in the contentless
//! FTS table and remembers the hash of the indexed bytes in `content_index`, so an unchanged file
//! is not read again.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nexus_db::repo::content::{self, ContentIndex};
use nexus_db::repo::entries::{self, FileEntry};
use nexus_db::repo::roots::StorageRoot;
use nexus_filesystem::{FsError, Links, RawMetadata, RootHandle, hash_bytes, read_range, stat};
use tokio::task::spawn_blocking;

use crate::error::Result;
use crate::{IndexError, Indexer};

/// Name of the extractor that is written to `content_index.extractor`.
pub const EXTRACTOR: &str = "plaintext-v1";
/// Default upper bound for content extraction: 2 MiB.
pub const DEFAULT_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Upper bound that the settings allow: 20 MiB.
pub const MAX_MAX_BYTES: u64 = 20 * 1024 * 1024;

const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// What one content run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContentSummary {
    /// Files whose text was (re)written.
    pub indexed: u64,
    /// Files whose stored hash showed that nothing changed.
    pub unchanged: u64,
    /// Files that were skipped (too large, binary, protected, placeholder or unreadable).
    pub skipped: u64,
    /// Files that could not be read or written because of an error.
    pub failed: u64,
}

/// The text of one file together with the hash of the bytes it was extracted from.
struct ExtractedFile {
    hash: Vec<u8>,
    modified_at: i64,
    text: Option<String>,
}

impl Indexer {
    /// Extracts the text of all small text files of a root.
    ///
    /// Files are processed one after another, with a yield between them, so that the run never
    /// competes with request handling for CPU time. `max_bytes` of 0 or a root with
    /// `index_content = false` disables the run.
    ///
    /// # Errors
    /// Fails if the database cannot be read or written. Files that cannot be read are counted in
    /// [`ContentSummary::skipped`] or [`ContentSummary::failed`] and do not stop the run.
    pub async fn index_content(
        &self,
        root: &StorageRoot,
        max_bytes: u64,
        cancel: Arc<AtomicBool>,
    ) -> Result<ContentSummary> {
        let mut summary = ContentSummary::default();
        if !root.index_content || max_bytes == 0 {
            return Ok(summary);
        }
        let max_size = i64::try_from(max_bytes).unwrap_or(i64::MAX);
        let candidates = {
            let mut conn = self.db().read().await?;
            entries::files_for_content(&mut conn, root.root_id, max_size).await?
        };
        let handle = Arc::new(crate::scan::open_root(self.db(), root).await?.handle);

        for candidate in candidates {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            self.index_candidate(&handle, &candidate, max_bytes, &mut summary)
                .await?;
            tokio::task::yield_now().await;
        }
        Ok(summary)
    }

    /// Extracts the text of the named files only (watcher fast path, S4-04).
    ///
    /// Paths that are no longer in the index or are no longer files are skipped. Everything else
    /// behaves like [`Indexer::index_content`], including the protection list and the hash check.
    ///
    /// # Errors
    /// Fails if the database cannot be read or written. Files that cannot be read are counted in
    /// [`ContentSummary::skipped`] or [`ContentSummary::failed`] and do not stop the run.
    pub async fn index_files(
        &self,
        root: &StorageRoot,
        rel_paths: &[String],
        max_bytes: u64,
        cancel: Arc<AtomicBool>,
    ) -> Result<ContentSummary> {
        let mut summary = ContentSummary::default();
        if !root.index_content || max_bytes == 0 || rel_paths.is_empty() {
            return Ok(summary);
        }
        let handle = Arc::new(crate::scan::open_root(self.db(), root).await?.handle);
        for rel_path in rel_paths {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let key = nexus_filesystem::PathKey::of(rel_path.trim_matches('\\'))
                .as_str()
                .to_owned();
            let candidate = {
                let mut conn = self.db().read().await?;
                entries::get_by_rel_path(&mut conn, root.root_id, &key).await?
            };
            let Some(candidate) = candidate else {
                summary.skipped += 1;
                continue;
            };
            if candidate.entry.kind != nexus_db::repo::entries::EntryKind::File {
                continue;
            }
            self.index_candidate(&handle, &candidate, max_bytes, &mut summary)
                .await?;
            tokio::task::yield_now().await;
        }
        Ok(summary)
    }

    /// Extracts and stores the text of one indexed file.
    async fn index_candidate(
        &self,
        handle: &Arc<RootHandle>,
        candidate: &FileEntry,
        max_bytes: u64,
        summary: &mut ContentSummary,
    ) -> Result<()> {
        // The shared protection list of SECURITY.md 3 works on the absolute path: the browser and
        // `%APPDATA%` rules need the folders above the root.
        let absolute = format!("{}\\{}", handle.path().as_str(), candidate.entry.rel_path);
        if nexus_filesystem::is_protected_path(&absolute) {
            self.clear_content(candidate.entry_id).await?;
            summary.skipped += 1;
            return Ok(());
        }
        // A hard link is a second name of the same file. The check runs before the unchanged test,
        // because a protected name can appear without a change of the content (SEC-25).
        let worker = Arc::clone(handle);
        let rel_path = candidate.entry.rel_path.clone();
        let is_alias = spawn_blocking(move || is_protected_alias(&worker, &rel_path)).await;
        if is_alias.unwrap_or(true) {
            self.clear_content(candidate.entry_id).await?;
            summary.skipped += 1;
            return Ok(());
        }
        if is_placeholder(attributes(&candidate.entry)) {
            self.clear_content(candidate.entry_id).await?;
            summary.skipped += 1;
            return Ok(());
        }
        if self.is_unchanged(candidate).await? {
            summary.unchanged += 1;
            return Ok(());
        }

        let entry_id = candidate.entry_id;
        let rel_path = candidate.entry.rel_path.clone();
        let worker = Arc::clone(handle);
        let read = spawn_blocking(move || read_text(&worker, &rel_path, max_bytes)).await;
        let read = match read {
            Ok(read) => read,
            Err(_) => {
                summary.failed += 1;
                return Ok(());
            }
        };
        match read {
            Ok(Some(file)) if file.modified_at == candidate.entry.modified_at => {
                self.store_content(entry_id, &file, true).await?;
                summary.indexed += 1;
            }
            Ok(Some(file)) => {
                // The file changed since the scan. Index what was read, but do not attach the
                // hash to the old modification time; the next scan will reconcile the row.
                self.store_content(entry_id, &file, false).await?;
                summary.indexed += 1;
            }
            Ok(None) => {
                self.clear_content(entry_id).await?;
                summary.skipped += 1;
            }
            Err(_) => {
                summary.failed += 1;
            }
        }
        Ok(())
    }

    async fn is_unchanged(&self, candidate: &FileEntry) -> Result<bool> {
        let (Some(hash), Some(hash_mtime)) = (
            candidate.entry.content_hash.as_deref(),
            candidate.entry.hash_mtime,
        ) else {
            return Ok(false);
        };
        if hash_mtime != candidate.entry.modified_at {
            return Ok(false);
        }
        let mut conn = self.db().read().await?;
        let Some(indexed) = content::get(&mut conn, candidate.entry_id).await? else {
            return Ok(false);
        };
        Ok(indexed.indexed_hash == hash && indexed.extractor == EXTRACTOR)
    }

    async fn store_content(
        &self,
        entry_id: i64,
        file: &ExtractedFile,
        remember_hash: bool,
    ) -> Result<()> {
        let text = file.text.as_deref().unwrap_or_default();
        let char_count = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
        let indexed_at = crate::scan::now_ms();
        let row = ContentIndex {
            entry_id,
            indexed_hash: file.hash.clone(),
            extractor: EXTRACTOR.to_owned(),
            char_count,
            truncated: false,
            indexed_at,
        };
        self.db()
            .write(async |conn| {
                if file.text.is_some() {
                    content::set_body(conn, entry_id, text).await?;
                } else {
                    content::clear_body(conn, entry_id).await?;
                }
                content::upsert(conn, &row).await?;
                if remember_hash {
                    entries::set_content_hash(conn, entry_id, &file.hash, file.modified_at).await?;
                }
                Ok(())
            })
            .await?;
        Ok(())
    }

    async fn clear_content(&self, entry_id: i64) -> Result<()> {
        self.db()
            .write(async |conn| {
                content::clear_body(conn, entry_id).await?;
                content::delete(conn, entry_id).await?;
                Ok(())
            })
            .await?;
        Ok(())
    }
}

/// Whether an existing file is also known under a protected name.
///
/// A file that cannot be opened is reported by the read that follows.
fn is_protected_alias(root: &RootHandle, rel_path: &str) -> bool {
    root.scope(rel_path, Links::Deny)
        .is_ok_and(|path| nexus_filesystem::is_protected(&path).unwrap_or(true))
}

/// Reads at most `max_bytes` of a file and decodes them.
///
/// Returns `None` for files that are too large, are links, are OneDrive placeholders without local
/// data or are not regular files.
fn read_text(root: &RootHandle, rel_path: &str, max_bytes: u64) -> Result<Option<ExtractedFile>> {
    let path = root.scope(rel_path, Links::Deny)?;
    let metadata = match stat(&path) {
        Ok(metadata) => metadata,
        Err(FsError::NotFound) => return Ok(None),
        Err(error) => return Err(IndexError::Fs(error)),
    };
    if !is_regular_file(&metadata) || is_placeholder(metadata.attributes) {
        return Ok(None);
    }
    if metadata.size.is_none_or(|size| size > max_bytes) {
        return Ok(None);
    }
    let length = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    let part = read_range(&path, 0, length)?;
    if part.truncated || part.total_size > max_bytes {
        return Ok(None);
    }
    Ok(Some(ExtractedFile {
        hash: hash_bytes(&part.bytes).as_bytes().to_vec(),
        modified_at: metadata.modified_at,
        text: extract_text(&part.bytes),
    }))
}

fn is_regular_file(metadata: &RawMetadata) -> bool {
    metadata.kind == nexus_filesystem::EntryKind::File
}

fn attributes(entry: &nexus_db::repo::entries::NewEntry) -> u32 {
    u32::try_from(entry.attributes).unwrap_or(u32::MAX)
}

/// OneDrive files that only exist in the cloud would be downloaded when read. Skip them.
fn is_placeholder(attributes: u32) -> bool {
    attributes
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
}

/// Decodes text files: UTF-8 (with or without BOM), UTF-16 with BOM, or Latin-1 when the bytes
/// look like text. Everything else is treated as binary and returns `None`.
fn extract_text(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(rest).ok().map(str::to_owned);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, false);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Some(text.to_owned());
    }
    // Latin-1 has no NUL byte in normal text, and controls are rare.
    if bytes.contains(&0) {
        return None;
    }
    let controls = bytes
        .iter()
        .filter(|byte| **byte < 0x20 && !matches!(**byte, b'\t' | b'\n' | b'\r' | 0x0C))
        .count();
    if controls > (bytes.len() / 100).max(8) {
        return None;
    }
    Some(bytes.iter().map(|byte| char::from(*byte)).collect())
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_is_decoded_with_and_without_bom() {
        assert_eq!(
            extract_text("Grüße 😀".as_bytes()),
            Some("Grüße 😀".to_owned())
        );
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice("Grüße".as_bytes());
        assert_eq!(extract_text(&with_bom), Some("Grüße".to_owned()));
    }

    #[test]
    fn utf16_is_decoded_in_both_byte_orders() {
        let text = "Grüße 😀";
        let mut little = vec![0xFF, 0xFE];
        little.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(extract_text(&little), Some(text.to_owned()));

        let mut big = vec![0xFE, 0xFF];
        big.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        assert_eq!(extract_text(&big), Some(text.to_owned()));
    }

    #[test]
    fn latin1_is_accepted_when_the_bytes_look_like_text() {
        assert_eq!(
            extract_text(&[0x47, 0x72, 0xFC, 0xDF, 0x65]),
            Some("Grüße".to_owned())
        );
    }

    #[test]
    fn binary_data_is_skipped() {
        assert_eq!(extract_text(b"\x89PNG\r\n\x1A\n\0"), None);
        assert_eq!(extract_text(&[0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x01]), None);
    }

    #[test]
    fn protected_names_are_recognized() {
        for path in [
            r"C:\root\.env",
            r"C:\root\.env.local",
            r"C:\root\sub\server.pem",
            r"C:\root\PRIVATE.KEY",
            r"C:\root\id_rsa",
            r"C:\root\id_rsa.pub",
            r"C:\root\id_ed25519",
            r"C:\root\vault.kdbx",
            r"C:\root\credentials.json",
            r"C:\root\project\.git\config",
            // A root that is itself a repository has `.git` directly below it.
            r"C:\root\.git\config",
            r"C:\root\.GIT\CONFIG",
        ] {
            assert!(nexus_filesystem::is_protected_path(path), "{path}");
        }
        for path in [
            r"C:\root\notes.txt",
            r"C:\root\environment.txt",
            r"C:\root\keyboard.keymap",
            r"C:\root\config\settings.json",
        ] {
            assert!(!nexus_filesystem::is_protected_path(path), "{path}");
        }
    }

    /// The former list in this module was shorter than the one for writing. A browser profile was
    /// therefore indexed although the same file could never be changed (S6-00).
    #[test]
    fn browser_profiles_are_not_indexed() {
        for path in [
            r"C:\Users\tester\AppData\Local\Google\Chrome\User Data\Default\Login Data",
            r"C:\Users\tester\AppData\Roaming\Mozilla\Firefox\Profiles\x\places.sqlite",
        ] {
            assert!(nexus_filesystem::is_protected_path(path), "{path}");
        }
    }

    #[test]
    fn placeholders_are_recognized() {
        assert!(is_placeholder(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS));
        assert!(is_placeholder(FILE_ATTRIBUTE_OFFLINE));
        assert!(!is_placeholder(0x20));
    }
}
