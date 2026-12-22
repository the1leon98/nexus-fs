//! Low-level access through handles. All unsafe code for files and folders is in this module.
//!
//! Nothing here follows a link: every open uses `FILE_OPEN_REPARSE_POINT`, and names are always
//! relative to the handle of an already checked folder.

use std::fs::File;
use std::io;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};

use windows::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
    FILE_SYNCHRONOUS_IO_NONALERT, FileRenameInformationEx, NtCreateFile, NtSetInformationFile,
};
use windows::Win32::Foundation::{
    ERROR_HANDLE_EOF, ERROR_INVALID_FUNCTION, ERROR_INVALID_NAME, ERROR_INVALID_PARAMETER,
    ERROR_NOT_SUPPORTED, HANDLE, OBJ_CASE_INSENSITIVE, RtlNtStatusToDosError, UNICODE_STRING,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ACCESS_RIGHTS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES, FILE_ID_INFO,
    FILE_INFO_BY_HANDLE_CLASS, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO,
    FILE_SHARE_DELETE, FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO,
    FileAttributeTagInfo, FileBasicInfo, FileDispositionInfoEx, FileIdInfo, FileStandardInfo,
    FindClose, FindFirstFileNameW, FindNextFileNameW, FlushFileBuffers,
    GETFINALPATHNAMEBYHANDLE_FLAGS, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    SYNCHRONIZE, SetFileInformationByHandle,
};
use windows::Win32::System::IO::{DeviceIoControl, IO_STATUS_BLOCK};
use windows::Win32::System::Ioctl::FSCTL_GET_REPARSE_POINT;
use windows::core::{HSTRING, PWSTR};

use crate::error::io_error;
use crate::path::NormalizedPath;

pub(crate) const TAG_JUNCTION: u32 = 0xA000_0003;
pub(crate) const TAG_SYMLINK: u32 = 0xA000_000C;
/// Set in the tag of every reparse point that stands for another file or folder.
const TAG_NAME_SURROGATE: u32 = 0x2000_0000;

/// Other programs may read, write, rename and delete while NEXUS holds a handle.
pub(crate) const SHARE_ALL: FILE_SHARE_MODE =
    FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0);
/// Like [`SHARE_ALL`], but the file cannot be renamed, replaced or deleted.
pub(crate) const SHARE_PINNED: FILE_SHARE_MODE =
    FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);

/// Attributes and reparse tag of an open object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attributes {
    pub flags: u32,
    /// `Some` for every reparse point, also for those that are not links (OneDrive).
    pub tag: Option<u32>,
}

impl Attributes {
    /// `raw_tag` is only meaningful if the attribute for reparse points is set.
    pub fn new(flags: u32, raw_tag: u32) -> Self {
        let is_reparse_point = flags & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
        Self {
            flags,
            tag: is_reparse_point.then_some(raw_tag),
        }
    }

    pub fn is_dir(self) -> bool {
        self.flags & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }

    /// Whether the object stands for another one. Placeholders of cloud storage do not.
    pub fn is_link(self) -> bool {
        self.tag.is_some_and(|tag| tag & TAG_NAME_SURROGATE != 0)
    }
}

/// Opens a folder by its absolute path, only to obtain the starting point for relative opens.
pub(crate) fn open_absolute_dir(path: &NormalizedPath, follow_links: bool) -> io::Result<File> {
    open_absolute_dir_with(path, follow_links, SHARE_ALL, FILE_READ_ATTRIBUTES)
}

/// Opens a folder whose handle must block renames (SECURITY.md 6).
///
/// `FILE_LIST_DIRECTORY` is not used to read the folder; without a data access right the sharing
/// check does not apply and the folder could still be renamed. Together with [`SHARE_PINNED`]
/// Windows refuses a concurrent open with delete access, so neither this folder nor one of its
/// ancestors can be renamed or replaced while the handle is open.
pub(crate) fn open_pinned_dir(path: &NormalizedPath) -> io::Result<File> {
    open_absolute_dir_with(path, false, SHARE_PINNED, FILE_LIST_DIRECTORY)
}

/// Opens a folder by its absolute path with an explicit share mode and access.
fn open_absolute_dir_with(
    path: &NormalizedPath,
    follow_links: bool,
    share: FILE_SHARE_MODE,
    access: FILE_ACCESS_RIGHTS,
) -> io::Result<File> {
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if !follow_links {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    std::fs::OpenOptions::new()
        .access_mode((access | FILE_READ_ATTRIBUTES | SYNCHRONIZE).0)
        .share_mode(share.0)
        .custom_flags(flags.0)
        .open(path.to_win32_long())
}

/// Opens `name`, a single component, inside the open folder `parent`.
///
/// Only attributes are requested, so the handle does not get in the way of other programs.
pub(crate) fn open_child(parent: &File, name: &str) -> io::Result<File> {
    if name.is_empty() || name.contains(['\\', '/']) {
        return Err(win32_error(ERROR_INVALID_NAME.0));
    }
    open_relative(parent, name, FILE_READ_ATTRIBUTES, SHARE_ALL)
}

/// Opens the object behind `file` again with other rights.
///
/// An empty name refers to the object of the handle itself, so a rename in between has no effect.
pub(crate) fn reopen(
    file: &File,
    access: FILE_ACCESS_RIGHTS,
    share: FILE_SHARE_MODE,
) -> io::Result<File> {
    open_relative(file, "", access, share)
}

/// Creates a new file or folder `name` inside the open folder `parent`.
///
/// The call fails with "already exists" if the name is taken, so an existing link is never
/// followed or replaced.
pub(crate) fn create_child(
    parent: &File,
    name: &str,
    access: FILE_ACCESS_RIGHTS,
    directory: bool,
) -> io::Result<File> {
    if name.is_empty() || name.contains(['\\', '/']) {
        return Err(win32_error(ERROR_INVALID_NAME.0));
    }
    let options = if directory {
        FILE_DIRECTORY_FILE
    } else {
        FILE_NON_DIRECTORY_FILE
    } | FILE_OPEN_REPARSE_POINT
        | FILE_SYNCHRONOUS_IO_NONALERT;
    open_relative_with(parent, name, access, SHARE_ALL, FILE_CREATE, options)
}

fn open_relative(
    base: &File,
    name: &str,
    access: FILE_ACCESS_RIGHTS,
    share: FILE_SHARE_MODE,
) -> io::Result<File> {
    open_relative_with(
        base,
        name,
        access,
        share,
        FILE_OPEN,
        FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
    )
}

fn open_relative_with(
    base: &File,
    name: &str,
    access: FILE_ACCESS_RIGHTS,
    share: FILE_SHARE_MODE,
    disposition: windows::Wdk::Storage::FileSystem::NTCREATEFILE_CREATE_DISPOSITION,
    options: windows::Wdk::Storage::FileSystem::NTCREATEFILE_CREATE_OPTIONS,
) -> io::Result<File> {
    let mut wide: Vec<u16> = name.encode_utf16().collect();
    let bytes = u16::try_from(wide.len() * 2).map_err(|_| win32_error(ERROR_INVALID_NAME.0))?;
    let object_name = UNICODE_STRING {
        Length: bytes,
        MaximumLength: bytes,
        Buffer: PWSTR(wide.as_mut_ptr()),
    };
    let attributes = OBJECT_ATTRIBUTES {
        #[allow(clippy::cast_possible_truncation)] // 48 bytes.
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: HANDLE(base.as_raw_handle()),
        ObjectName: &raw const object_name,
        Attributes: OBJ_CASE_INSENSITIVE,
        ..Default::default()
    };
    let mut io_status = IO_STATUS_BLOCK::default();
    let mut handle = HANDLE::default();
    // SAFETY: All pointers refer to local values that live until the call returns, `bytes` is the
    // exact size of the name, and `base` keeps its handle open. The call is synchronous.
    let status = unsafe {
        NtCreateFile(
            &raw mut handle,
            access | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            &raw const attributes,
            &raw mut io_status,
            None,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            share,
            disposition,
            options,
            None,
            0,
        )
    };
    if status.is_err() {
        // SAFETY: Converts an integer.
        return Err(win32_error(unsafe { RtlNtStatusToDosError(status) }));
    }
    // SAFETY: The call succeeded, so the handle is valid and nobody else owns it.
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

fn win32_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code.cast_signed())
}

/// Reads one of the fixed-size information classes.
///
/// # Safety
/// `T` must be the structure that Windows documents for `class`, and all bit patterns must be
/// valid for it.
unsafe fn query<T: Default>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS) -> io::Result<T> {
    let mut info = T::default();
    // SAFETY: The pointer and the size describe `info`; the caller guarantees the matching type.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            class,
            (&raw mut info).cast(),
            u32::try_from(size_of::<T>()).unwrap_or(0),
        )
    }
    .map_err(io_error)?;
    Ok(info)
}

pub(crate) fn attributes(file: &File) -> io::Result<Attributes> {
    // SAFETY: Documented pair of class and structure, which consists of two integers.
    match unsafe { query::<FILE_ATTRIBUTE_TAG_INFO>(file, FileAttributeTagInfo) } {
        Ok(info) => Ok(Attributes::new(info.FileAttributes, info.ReparseTag)),
        // exFAT and FAT32 have no reparse points and do not know this class. Should such a file
        // system report one nevertheless, its kind is unknown and it counts as a link.
        Err(error) if is_unsupported(&error) => Ok(Attributes::new(
            basic_info(file)?.FileAttributes,
            TAG_NAME_SURROGATE,
        )),
        Err(error) => Err(error),
    }
}

/// Whether the file system does not know the requested kind of information.
pub(crate) fn is_unsupported(error: &io::Error) -> bool {
    error.raw_os_error().is_some_and(|code| {
        [
            ERROR_INVALID_FUNCTION,
            ERROR_INVALID_PARAMETER,
            ERROR_NOT_SUPPORTED,
        ]
        .iter()
        .any(|unsupported| unsupported.0 == code.cast_unsigned())
    })
}

pub(crate) fn basic_info(file: &File) -> io::Result<FILE_BASIC_INFO> {
    // SAFETY: Documented pair of class and structure, which consists of integers.
    unsafe { query(file, FileBasicInfo) }
}

pub(crate) fn standard_info(file: &File) -> io::Result<FILE_STANDARD_INFO> {
    // SAFETY: Documented pair of class and structure; Windows writes 0 or 1 into its booleans.
    unsafe { query(file, FileStandardInfo) }
}

pub(crate) fn id_info(file: &File) -> io::Result<FILE_ID_INFO> {
    // SAFETY: Documented pair of class and structure, which consists of integers.
    unsafe { query(file, FileIdInfo) }
}

/// Returns the serial number of the volume that holds the open object.
pub(crate) fn volume_serial(file: &File) -> io::Result<u64> {
    Ok(id_info(file)?.VolumeSerialNumber)
}

/// Renames or moves the object behind `file` into `new_parent` and gives it `new_name`.
///
/// The operating system resolves `new_name` relative to the open folder handle, not from a path
/// text (SECURITY.md 4.2, D-132). `replace` is only true for the atomic write of an existing file.
pub(crate) fn rename_entry(
    file: &File,
    new_parent: &File,
    new_name: &str,
    replace: bool,
) -> io::Result<()> {
    if new_name.is_empty() || new_name.contains(['\\', '/']) {
        return Err(win32_error(ERROR_INVALID_NAME.0));
    }
    const FILE_RENAME_FLAG_REPLACE_IF_EXISTS: u32 = 0x0000_0001;
    const FILE_RENAME_FLAG_POSIX_SEMANTICS: u32 = 0x0000_0002;
    let name: Vec<u16> = new_name.encode_utf16().collect();
    let name_bytes =
        u32::try_from(name.len() * 2).map_err(|_| win32_error(ERROR_INVALID_NAME.0))?;
    let header = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let total = header
        .checked_add(name.len() * 2)
        .ok_or_else(|| win32_error(ERROR_INVALID_NAME.0))?;
    // Aligned storage for the structure plus the variable-length name.
    let mut buffer = vec![0u64; total.div_ceil(8)];
    // SAFETY: The buffer is large enough and aligned for `FILE_RENAME_INFO`. The name is copied
    // into the trailing space that the structure declares for it.
    unsafe {
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        info.write(FILE_RENAME_INFO::default());
        let flags = if replace {
            FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS
        } else {
            0
        };
        (*info).Anonymous.Flags = flags;
        (*info).RootDirectory = HANDLE(new_parent.as_raw_handle());
        (*info).FileNameLength = name_bytes;
        std::ptr::copy_nonoverlapping(name.as_ptr(), (*info).FileName.as_mut_ptr(), name.len());
        let mut io_status = IO_STATUS_BLOCK::default();
        let status = NtSetInformationFile(
            HANDLE(file.as_raw_handle()),
            &raw mut io_status,
            info.cast(),
            u32::try_from(total).map_err(|_| win32_error(ERROR_INVALID_NAME.0))?,
            FileRenameInformationEx,
        );
        if status.is_err() {
            // SAFETY: Converts an integer; the outer block is already unsafe.
            return Err(win32_error(RtlNtStatusToDosError(status)));
        }
    }
    Ok(())
}

/// Marks an open object as deleted.
///
/// Only used for NEXUS temp files and snapshots (D-109, D-142); user files go to the recycle bin.
/// The handle must have been opened with `DELETE` access.
pub(crate) fn delete_entry(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO_EX {
        Flags: windows::Win32::Storage::FileSystem::FILE_DISPOSITION_INFO_EX_FLAGS(
            FILE_DISPOSITION_FLAG_DELETE.0 | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0,
        ),
    };
    // SAFETY: The pointer and the size describe `info`, which is the documented structure for the
    // class.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileDispositionInfoEx,
            (&raw const info).cast(),
            u32::try_from(size_of::<FILE_DISPOSITION_INFO_EX>()).unwrap_or(0),
        )
    }
    .map_err(io_error)
}

/// Forces written bytes to the disk before the name is changed.
pub(crate) fn flush_file(file: &File) -> io::Result<()> {
    // SAFETY: The handle belongs to an open file.
    unsafe { FlushFileBuffers(HANDLE(file.as_raw_handle())) }.map_err(io_error)
}

/// Fills `buffer` with the next block of a folder listing. Returns `false` at the end.
pub(crate) fn next_dir_block(
    dir: &File,
    class: FILE_INFO_BY_HANDLE_CLASS,
    buffer: &mut [u64],
) -> io::Result<bool> {
    use windows::Win32::Foundation::ERROR_NO_MORE_FILES;

    let size = u32::try_from(size_of_val(buffer)).unwrap_or(u32::MAX);
    // SAFETY: The pointer and the size describe `buffer`, which is aligned to 8 bytes.
    let result = unsafe {
        GetFileInformationByHandleEx(
            HANDLE(dir.as_raw_handle()),
            class,
            buffer.as_mut_ptr().cast(),
            size,
        )
    };
    match result {
        Ok(()) => Ok(true),
        Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => Ok(false),
        Err(error) => Err(io_error(error)),
    }
}

/// Returns the current path of an open object as Windows resolves it, with a `\\?\` prefix.
pub(crate) fn final_path(
    file: &File,
    format: GETFINALPATHNAMEBYHANDLE_FLAGS,
) -> io::Result<String> {
    let mut buffer = vec![0; 512];
    loop {
        // SAFETY: The wrapper passes the length of the buffer.
        let length =
            unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buffer, format) }
                as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        // On success without, on failure with the terminating NUL.
        if length < buffer.len() {
            return String::from_utf16(&buffer[..length])
                .map_err(|_| win32_error(ERROR_INVALID_NAME.0));
        }
        buffer.resize(length + 1, 0);
    }
}

/// Returns every name (hard link) of a file, relative to the root of its volume (`\dir\name`).
pub(crate) fn link_names(path: &NormalizedPath) -> io::Result<Vec<String>> {
    // The longest path that Windows supports, so no second call for a larger buffer is needed.
    const CAPACITY: u32 = 32_768;
    let mut buffer = vec![0_u16; CAPACITY as usize];
    let mut length = CAPACITY;
    let text = |buffer: &[u16]| {
        let end = buffer.iter().position(|unit| *unit == 0);
        String::from_utf16(&buffer[..end.unwrap_or(buffer.len())])
            .map_err(|_| win32_error(ERROR_INVALID_NAME.0))
    };
    // SAFETY: `length` holds the capacity of `buffer` in UTF-16 units, and both outlive the call.
    let search = unsafe {
        FindFirstFileNameW(
            &HSTRING::from(path.to_win32_long()),
            0,
            &raw mut length,
            PWSTR(buffer.as_mut_ptr()),
        )
    }
    .map_err(io_error)?;
    let mut names = Vec::new();
    let result = loop {
        match text(&buffer) {
            Ok(name) => names.push(name),
            Err(error) => break Err(error),
        }
        length = CAPACITY;
        // SAFETY: `search` is the open search handle; buffer and length are used as above.
        match unsafe { FindNextFileNameW(search, &raw mut length, PWSTR(buffer.as_mut_ptr())) } {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_HANDLE_EOF.to_hresult() => break Ok(names),
            Err(error) => break Err(io_error(error)),
        }
    };
    // SAFETY: the search handle came from `FindFirstFileNameW` and is closed exactly once.
    let _ = unsafe { FindClose(search) };
    result
}

/// Reads where a junction or symlink points to, without opening the target.
///
/// Returns `None` for other kinds of links and for damaged data.
pub(crate) fn link_target(link: &File) -> io::Result<Option<String>> {
    // MAXIMUM_REPARSE_DATA_BUFFER_SIZE
    let mut buffer = vec![0u8; 16 * 1024];
    let mut length = 0;
    // SAFETY: The pointer and the size describe `buffer`, and `length` is valid for writes. The
    // handle is synchronous, so no OVERLAPPED structure is needed.
    unsafe {
        DeviceIoControl(
            HANDLE(link.as_raw_handle()),
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(buffer.as_mut_ptr().cast()),
            u32::try_from(buffer.len()).unwrap_or(0),
            Some(&raw mut length),
            None,
        )
    }
    .map_err(io_error)?;
    buffer.truncate(length as usize);
    Ok(parse_link_target(&buffer))
}

/// Parses a `REPARSE_DATA_BUFFER`. Offsets come from the disk and are never trusted.
fn parse_link_target(data: &[u8]) -> Option<String> {
    let u16_at = |offset: usize| {
        let bytes = data.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    };
    let tag = u32::from(u16_at(0)?) | u32::from(u16_at(2)?) << 16;
    let names = match tag {
        TAG_JUNCTION => 16,
        TAG_SYMLINK => 20, // Four more bytes of flags.
        _ => return None,
    };
    let start = names + usize::from(u16_at(8)?);
    let name = data.get(start..start + usize::from(u16_at(10)?))?;
    let units: Vec<u16> = name
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&units).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use windows::Win32::Storage::FileSystem::{FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA};
    use windows::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;

    use super::*;

    /// Reparse data of a junction to `target`, an absolute path without prefix.
    fn junction_data(target: &str) -> Vec<u8> {
        let name: Vec<u8> = format!(r"\??\{target}")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let name_length = u16::try_from(name.len()).unwrap();
        let mut data = TAG_JUNCTION.to_le_bytes().to_vec();
        // Data length, reserved, substitute name (offset, length), print name (offset, length).
        for value in [name_length + 12, 0, 0, name_length, name_length + 2, 0] {
            data.extend(value.to_le_bytes());
        }
        data.extend(&name);
        data.extend([0; 4]); // Both names end with a NUL.
        data
    }

    /// Turns an existing empty folder into a junction without replacing the folder.
    pub(crate) fn convert_to_junction(dir: &std::path::Path, target: &str) {
        let dir = std::fs::OpenOptions::new()
            .access_mode((FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES).0)
            .share_mode(SHARE_ALL.0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(dir)
            .unwrap();
        let data = junction_data(target);
        // SAFETY: The pointer and the size describe `data`.
        unsafe {
            DeviceIoControl(
                HANDLE(dir.as_raw_handle()),
                FSCTL_SET_REPARSE_POINT,
                Some(data.as_ptr().cast()),
                u32::try_from(data.len()).unwrap(),
                None,
                0,
                None,
                None,
            )
        }
        .unwrap();
    }

    #[test]
    fn link_data_is_parsed() {
        let data = junction_data(r"C:\Grüße");
        assert_eq!(parse_link_target(&data).as_deref(), Some(r"\??\C:\Grüße"));
    }

    #[test]
    fn damaged_link_data_never_panics() {
        let data = junction_data(r"C:\x");
        for length in 0..data.len() {
            let _ = parse_link_target(&data[..length]);
        }
        for index in 0..data.len() {
            let mut damaged = data.clone();
            damaged[index] = 0xFF;
            let _ = parse_link_target(&damaged);
        }
    }

    #[test]
    fn child_names_are_single_components() {
        let dir = tempfile::tempdir().unwrap();
        let path = NormalizedPath::parse(dir.path().to_str().unwrap()).unwrap();
        let handle = open_absolute_dir(&path, true).unwrap();
        for name in ["", r"a\b", "a/b", r"..\x"] {
            assert!(open_child(&handle, name).is_err(), "{name:?}");
        }
    }
}
