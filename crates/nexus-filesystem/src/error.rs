//! Errors of the path layer.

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
