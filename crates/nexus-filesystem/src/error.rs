//! Errors of the file engine.

use std::io;

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_DISK_FULL, ERROR_FILE_EXISTS,
    ERROR_FILE_NOT_FOUND, ERROR_HANDLE_DISK_FULL, ERROR_LOCK_VIOLATION, ERROR_NOT_SAME_DEVICE,
    ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, WIN32_ERROR,
};

/// Why an operation inside a storage root failed.
#[derive(Debug, thiserror::Error)]
pub enum FsError {
    /// The path is invalid or leads outside the allowed roots.
    #[error(transparent)]
    Path(#[from] PathError),
    /// The path contains a link that must not be followed (`REPARSE_POINT_DENIED`).
    #[error("the path contains a link")]
    ReparsePointDenied,
    /// Links refer to each other, or there are too many of them.
    #[error("too many links")]
    LinkLoop,
    /// The file or folder does not exist.
    #[error("not found")]
    NotFound,
    /// Windows denied the access.
    #[error("access denied")]
    AccessDenied,
    /// Another program uses the file exclusively.
    #[error("the file is in use")]
    Locked,
    /// A file or folder with this name already exists.
    #[error("the name is already taken")]
    AlreadyExists,
    /// The source and target are on different volumes.
    #[error("source and target are on different volumes")]
    CrossVolume,
    /// The volume has no free space left.
    #[error("the volume is full")]
    DiskFull,
    /// The volume has no recycle bin; deleting is refused (D-142).
    #[error("the volume has no recycle bin")]
    NoRecycleBin,
    /// The request would touch more entries than allowed.
    #[error("the request is too large")]
    TooLarge,
    /// The entry does not lie directly in the given folder.
    #[error("the entry is not a direct child of the folder")]
    NotAChild,
    /// A folder was expected.
    #[error("not a folder")]
    NotADirectory,
    /// A file was expected.
    #[error("not a file")]
    NotAFile,
    /// The name contains invalid UTF-16 and cannot be represented.
    #[error("the name is not valid Unicode")]
    NameNotUnicode,
    /// Opening this kind of file could run a program.
    #[error("files of this type are not opened")]
    NotAllowed,
    /// A deliberate abort of the `fault-injection` feature; the feature is never enabled in a
    /// release build.
    #[error("the write was stopped by fault injection")]
    Injected,
    /// Any other operating system error.
    #[error(transparent)]
    Io(io::Error),
}

impl From<io::Error> for FsError {
    fn from(error: io::Error) -> Self {
        let code = error
            .raw_os_error()
            .map(|code| WIN32_ERROR(code.cast_unsigned()));
        match code {
            Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => Self::NotFound,
            Some(ERROR_ACCESS_DENIED) => Self::AccessDenied,
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => Self::Locked,
            Some(ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS) => Self::AlreadyExists,
            Some(ERROR_NOT_SAME_DEVICE) => Self::CrossVolume,
            Some(ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL) => Self::DiskFull,
            _ => Self::Io(error),
        }
    }
}

/// Keeps the plain Win32 code. The conversion in the `windows` crate stores the `HRESULT` instead,
/// and `io::Error::kind` does not understand it.
#[allow(clippy::needless_pass_by_value)] // Signature for `map_err`.
pub(crate) fn io_error(error: windows::core::Error) -> io::Error {
    match WIN32_ERROR::from_error(&error) {
        Some(WIN32_ERROR(code)) => io::Error::from_raw_os_error(code.cast_signed()),
        None => error.into(),
    }
}

/// Why a path was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// The path is syntactically not allowed (`PATH_INVALID`).
    #[error("invalid path: {reason}")]
    Invalid {
        /// The violated rule.
        reason: InvalidPath,
    },
    /// `..` leads out of the storage root (`PATH_OUTSIDE_ROOT`).
    #[error("path leads outside the storage root")]
    OutsideRoot,
}

impl From<InvalidPath> for PathError {
    fn from(reason: InvalidPath) -> Self {
        Self::Invalid { reason }
    }
}

/// The syntax rules of SECURITY.md 4.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidPath {
    /// Nothing was given.
    #[error("the path or name is empty")]
    Empty,
    /// An absolute drive path such as `C:\Folder` was expected.
    #[error("not an absolute drive path")]
    NotAbsolute,
    /// A path relative to a storage root was expected.
    #[error("not a relative path")]
    NotRelative,
    /// `\\.\`, `\\?\` or `\??\`.
    #[error("device paths and prefixed paths are not allowed")]
    DevicePath,
    /// `\\server\share`.
    #[error("network paths are not supported")]
    NetworkPath,
    /// `..` goes above the drive, for example `C:\..`.
    #[error("the path goes above the drive root")]
    AboveDriveRoot,
    /// A colon that does not belong to the drive letter.
    #[error("alternate data streams are not allowed")]
    AlternateDataStream,
    /// `CON`, `NUL`, `COM1` and similar, with or without an extension.
    #[error("the name is reserved by Windows")]
    ReservedName,
    /// A control character or one of `< > " | ? *`.
    #[error("the name contains a character that Windows does not allow")]
    ForbiddenCharacter,
    /// A component such as `...` or a single space.
    #[error("the name consists only of dots and spaces")]
    OnlyDotsAndSpaces,
    /// A new name contains `\` or `/`.
    #[error("the name contains a path separator")]
    Separator,
    /// A new name ends with a dot or a space.
    #[error("the name ends with a dot or a space")]
    TrailingDotOrSpace,
}
