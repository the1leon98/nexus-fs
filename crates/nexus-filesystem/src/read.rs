//! Reading operations on resolved paths.

use std::fs::File;
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::fs::FileExt;

use windows::Win32::Storage::FileSystem::{
    FILE_FULL_DIR_INFO, FILE_LIST_DIRECTORY, FILE_READ_DATA, FileFullDirectoryInfo,
};

use crate::error::FsError;
use crate::handle::{self, Attributes, SHARE_ALL, TAG_JUNCTION, TAG_SYMLINK};
use crate::scope::ScopedPath;

/// What a name in a folder refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// A file, also if its content is only stored in the cloud.
    File,
    /// A folder.
    Dir,
    /// A symbolic link to a file or folder.
    Symlink,
    /// A junction or a volume mounted in a folder.
    Junction,
    /// Any other link.
    ReparseOther,
}

impl EntryKind {
    fn new(attributes: Attributes) -> Self {
        match attributes.tag {
            Some(TAG_SYMLINK) => Self::Symlink,
            Some(TAG_JUNCTION) => Self::Junction,
            Some(_) if attributes.is_link() => Self::ReparseOther,
            _ if attributes.is_dir() => Self::Dir,
            _ => Self::File,
        }
    }
}

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    /// Name exactly as stored on disk.
    pub name: String,
    /// Kind; links are not followed.
    pub kind: EntryKind,
    /// Size in bytes, `None` for everything but files.
    pub size: Option<u64>,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub modified_at: i64,
    /// `FILE_ATTRIBUTE_*` flags.
    pub attributes: u32,
    /// Tag of a reparse point, also for those that are not links.
    pub reparse_tag: Option<u32>,
}

/// Metadata of a file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMetadata {
    /// Kind.
    pub kind: EntryKind,
    /// Size in bytes, `None` for folders.
    pub size: Option<u64>,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub modified_at: i64,
    /// `FILE_ATTRIBUTE_*` flags.
    pub attributes: u32,
    /// Tag of a reparse point that is not a link.
    pub reparse_tag: Option<u32>,
    /// File ID, `None` if the file system has none. It is only stable on volumes with
    /// [`crate::VolumeInfo::supports_file_ids`].
    pub fs_file_id: Option<[u8; 16]>,
    /// Number of names (hard links) of the file.
    pub link_count: u32,
}

/// Part of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadResult {
    /// The bytes that were read.
    pub bytes: Vec<u8>,
    /// Size of the whole file.
    pub total_size: u64,
    /// Whether the file continues after the returned bytes.
    pub truncated: bool,
}

/// Lists a folder in the order of the file system.
///
/// # Errors
/// Returns [`FsError::NotADirectory`] for files and [`FsError::ReparsePointDenied`] if the folder
/// has become a link since it was resolved.
pub fn read_dir(dir: &ScopedPath) -> Result<ReadDir, FsError> {
    if !handle::attributes(dir.file())?.is_dir() {
        return Err(FsError::NotADirectory);
    }
    let dir = handle::reopen(dir.file(), FILE_LIST_DIRECTORY, SHARE_ALL)?;
    // The folder can have been turned into a link since it was resolved. Listing it would not lead
    // outside, but the empty result would be misleading.
    if handle::attributes(&dir)?.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    Ok(ReadDir {
        dir,
        buffer: vec![0; 8 * 1024],
        next: None,
        finished: false,
    })
}

/// Iterator over the entries of a folder, without `.` and `..`.
///
/// A name that cannot be represented yields an error and the listing continues. After an error of
/// the operating system it ends.
#[derive(Debug)]
pub struct ReadDir {
    dir: File,
    /// 64 KiB, aligned for the structures that Windows writes.
    buffer: Vec<u64>,
    /// Byte offset of the next entry in the buffer.
    next: Option<usize>,
    finished: bool,
}

impl Iterator for ReadDir {
    type Item = Result<RawEntry, FsError>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.finished {
            let Some(offset) = self.next else {
                match handle::next_dir_block(&self.dir, FileFullDirectoryInfo, &mut self.buffer) {
                    Ok(true) => self.next = Some(0),
                    Ok(false) => self.finished = true,
                    Err(error) => {
                        self.finished = true;
                        return Some(Err(error.into()));
                    }
                }
                continue;
            };
            let Some((entry, next)) = parse_entry(&self.buffer, offset) else {
                self.finished = true;
                return Some(Err(FsError::Io(io::ErrorKind::InvalidData.into())));
            };
            self.next = next;
            match entry {
                Ok(entry) if matches!(entry.name.as_str(), "." | "..") => {}
                entry => return Some(entry),
            }
        }
        None
    }
}

/// Reads the entry at `offset` and returns it with the offset of the following one.
///
/// Returns `None` if the entry would exceed the buffer.
fn parse_entry(
    buffer: &[u64],
    offset: usize,
) -> Option<(Result<RawEntry, FsError>, Option<usize>)> {
    let size = size_of_val(buffer);
    if !offset.is_multiple_of(align_of::<FILE_FULL_DIR_INFO>())
        || offset.checked_add(size_of::<FILE_FULL_DIR_INFO>())? > size
    {
        return None;
    }
    // SAFETY: The structure lies completely inside the buffer (checked above), is aligned, and
    // consists of integers, for which every bit pattern is valid.
    let info = unsafe {
        &*buffer
            .as_ptr()
            .byte_add(offset)
            .cast::<FILE_FULL_DIR_INFO>()
    };
    let name_start = offset + offset_of!(FILE_FULL_DIR_INFO, FileName);
    let name_bytes = info.FileNameLength as usize;
    if name_start.checked_add(name_bytes)? > size {
        return None;
    }
    // SAFETY: The name lies completely inside the buffer (checked above) and is aligned to two
    // bytes because the structure is aligned.
    let name = unsafe {
        std::slice::from_raw_parts(
            buffer.as_ptr().byte_add(name_start).cast::<u16>(),
            name_bytes / 2,
        )
    };
    let next = match info.NextEntryOffset as usize {
        0 => None,
        distance => Some(offset.checked_add(distance)?),
    };

    // For reparse points, the field for extended attributes contains the tag.
    let attributes = Attributes::new(info.FileAttributes, info.EaSize);
    let kind = EntryKind::new(attributes);
    let entry = String::from_utf16(name)
        .map(|name| RawEntry {
            name,
            kind,
            size: file_size(kind, info.EndOfFile),
            created_at: unix_millis(info.CreationTime),
            modified_at: unix_millis(info.LastWriteTime),
            attributes: attributes.flags,
            reparse_tag: attributes.tag,
        })
        .map_err(|_| FsError::NameNotUnicode);
    Some((entry, next))
}

/// Returns the metadata of a file or folder.
///
/// # Errors
/// Fails if the object was deleted or cannot be queried.
pub fn stat(path: &ScopedPath) -> Result<RawMetadata, FsError> {
    let file = path.file();
    let attributes = handle::attributes(file)?;
    let basic = handle::basic_info(file)?;
    let standard = handle::standard_info(file)?;
    let fs_file_id = match handle::id_info(file) {
        Ok(info) => Some(info.FileId.Identifier),
        Err(error) if handle::is_unsupported(&error) => None,
        Err(error) => return Err(error.into()),
    };
    let kind = EntryKind::new(attributes);
    Ok(RawMetadata {
        kind,
        size: file_size(kind, standard.EndOfFile),
        created_at: unix_millis(basic.CreationTime),
        modified_at: unix_millis(basic.LastWriteTime),
        attributes: attributes.flags,
        reparse_tag: attributes.tag,
        fs_file_id,
        link_count: standard.NumberOfLinks,
    })
}

/// Reads up to `max_bytes` starting at `offset`.
///
/// # Errors
/// Returns [`FsError::NotAFile`] for folders and [`FsError::Locked`] if another program has
/// exclusive access.
pub fn read_range(path: &ScopedPath, offset: u64, max_bytes: usize) -> Result<ReadResult, FsError> {
    let (file, total_size) = open_for_reading(path)?;
    let available = usize::try_from(total_size.saturating_sub(offset)).unwrap_or(usize::MAX);
    let mut bytes = vec![0; available.min(max_bytes)];
    let mut filled = 0;
    while filled < bytes.len() {
        match file.seek_read(&mut bytes[filled..], offset + filled as u64) {
            Ok(0) => break, // The file became shorter in the meantime.
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    bytes.truncate(filled);
    Ok(ReadResult {
        truncated: offset.saturating_add(filled as u64) < total_size,
        bytes,
        total_size,
    })
}

/// Opens the content of a resolved file and returns its size.
pub(crate) fn open_for_reading(path: &ScopedPath) -> Result<(File, u64), FsError> {
    if handle::attributes(path.file())?.is_dir() {
        return Err(FsError::NotAFile);
    }
    let file = handle::reopen(path.file(), FILE_READ_DATA, SHARE_ALL)?;
    // The object can have been turned into a link since it was resolved.
    if handle::attributes(&file)?.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    let size = handle::standard_info(&file)?.EndOfFile;
    Ok((file, u64::try_from(size).unwrap_or(0)))
}

fn file_size(kind: EntryKind, size: i64) -> Option<u64> {
    (kind == EntryKind::File).then(|| u64::try_from(size).unwrap_or(0))
}

/// Converts 100-nanosecond steps since 1601 to milliseconds since 1970.
fn unix_millis(file_time: i64) -> i64 {
    const UNIX_EPOCH: i64 = 116_444_736_000_000_000;
    file_time.saturating_sub(UNIX_EPOCH).div_euclid(10_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_times_are_converted() {
        assert_eq!(unix_millis(116_444_736_000_000_000), 0);
        assert_eq!(unix_millis(116_444_736_010_000_000), 1_000);
        assert_eq!(unix_millis(116_444_735_999_999_999), -1);
        assert!(unix_millis(0) < 0);
    }

    #[test]
    fn damaged_listings_are_rejected() {
        let mut buffer = vec![0u64; 16];
        assert!(parse_entry(&buffer, 4).is_none(), "misaligned");
        assert!(parse_entry(&buffer, 128).is_none(), "behind the end");
        assert!(parse_entry(&buffer, usize::MAX - 7).is_none(), "overflow");
        let length_field = offset_of!(FILE_FULL_DIR_INFO, FileNameLength);
        // `FileNameLength` is the upper half of its 8-byte word.
        assert_eq!(length_field % 8, 4);
        buffer[length_field / 8] = 1000 << 32;
        assert!(parse_entry(&buffer, 0).is_none(), "name behind the end");
    }

    #[test]
    fn kinds_follow_the_reparse_tag() {
        let kind = |flags, tag| EntryKind::new(Attributes::new(flags, tag));
        assert_eq!(kind(0x20, 0), EntryKind::File);
        assert_eq!(kind(0x10, 0), EntryKind::Dir);
        assert_eq!(kind(0x410, TAG_JUNCTION), EntryKind::Junction);
        assert_eq!(kind(0x400, TAG_SYMLINK), EntryKind::Symlink);
        assert_eq!(kind(0x400, 0xA000_001D), EntryKind::ReparseOther);
        // OneDrive placeholders are normal files and folders.
        assert_eq!(kind(0x420, 0x9000_001A), EntryKind::File);
        assert_eq!(kind(0x410, 0x9000_001A), EntryKind::Dir);
        // Without the attribute, the field means something else.
        assert_eq!(kind(0x20, TAG_SYMLINK), EntryKind::File);
    }
}
