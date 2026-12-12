//! Errors of the index.

use nexus_db::DbError;
use nexus_filesystem::FsError;

/// Result alias used throughout this crate.
pub type Result<T, E = IndexError> = std::result::Result<T, E>;

/// Everything that can go wrong while indexing.
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    /// The file system could not be read.
    #[error(transparent)]
    Fs(#[from] FsError),
    /// The database could not be read or written.
    #[error(transparent)]
    Db(#[from] DbError),
    /// The volume of a root is unknown or currently not available.
    #[error("volume {0} is not available")]
    VolumeUnavailable(String),
    /// The root has no usable mount point in the database.
    #[error("root {0} has no mount point")]
    NoMountPoint(String),
    /// A folder that the index needs for a parent reference is missing.
    #[error("folder is not in the index: {0}")]
    FolderUnknown(String),
    /// A blocking task panicked or was cancelled by the runtime.
    #[error("index task failed")]
    Task(#[from] tokio::task::JoinError),
}

impl IndexError {
    /// Short code that is stored in `file_entries.index_error`.
    #[must_use]
    pub fn code(error: &FsError) -> String {
        match error {
            FsError::AccessDenied => "ACCESS_DENIED",
            FsError::NotFound => "NOT_FOUND",
            FsError::Locked => "LOCKED",
            FsError::AlreadyExists => "ALREADY_EXISTS",
            FsError::CrossVolume => "CROSS_VOLUME",
            FsError::DiskFull => "DISK_FULL",
            FsError::NoRecycleBin => "NO_RECYCLE_BIN",
            FsError::TooLarge => "TOO_LARGE",
            FsError::NotAChild => "NOT_A_CHILD",
            FsError::NotADirectory => "NOT_A_DIRECTORY",
            FsError::NotAFile => "NOT_A_FILE",
            FsError::ReparsePointDenied => "REPARSE_POINT_DENIED",
            FsError::LinkLoop => "LINK_LOOP",
            FsError::NameNotUnicode => "NOT_UNICODE",
            FsError::NotAllowed => "NOT_ALLOWED",
            FsError::Injected => "INJECTED",
            FsError::Path(_) => "PATH_INVALID",
            FsError::Io(_) => "IO_ERROR",
        }
        .to_owned()
    }
}
