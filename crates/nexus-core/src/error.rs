//! Conversion of internal errors into protocol errors (API.md 4).
//!
//! Details such as Windows error codes go to the log, not to the client.

use nexus_db::DbError;
use nexus_filesystem::{FsError, PathError};
use nexus_protocol::{ErrorCode, NexusError};

pub(crate) type Result<T> = std::result::Result<T, NexusError>;

#[allow(clippy::needless_pass_by_value)] // Signature for `map_err`.
pub(crate) fn db_error(error: DbError) -> NexusError {
    tracing::error!(?error, "database error");
    match error {
        DbError::SchemaTooNew { .. } => NexusError::new(
            ErrorCode::SchemaTooNew,
            "The database was created by a newer version of NEXUS",
        ),
        _ => NexusError::new(ErrorCode::Internal, "The database reported an error"),
    }
}

#[allow(clippy::needless_pass_by_value)] // Signature for `map_err`.
pub(crate) fn fs_error(error: FsError) -> NexusError {
    let code = match &error {
        FsError::Path(PathError::Invalid { .. }) => ErrorCode::PathInvalid,
        FsError::Path(PathError::OutsideRoot) => ErrorCode::PathOutsideRoot,
        FsError::ReparsePointDenied | FsError::LinkLoop => ErrorCode::ReparsePointDenied,
        FsError::NotFound => ErrorCode::NotFound,
        FsError::Locked => ErrorCode::Locked,
        FsError::NotADirectory | FsError::NotAFile | FsError::NotAllowed => {
            ErrorCode::InvalidArgument
        }
        FsError::AccessDenied | FsError::NameNotUnicode => ErrorCode::IoError,
        FsError::Io(source) => {
            tracing::warn!(?source, "file system error");
            return NexusError::new(ErrorCode::IoError, "Windows reported an error");
        }
    };
    NexusError::new(code, error.to_string())
}

/// Runs blocking file system calls without stopping other requests.
pub(crate) async fn blocking<T, F>(work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(?error, "a blocking task failed");
            Err(NexusError::new(ErrorCode::Internal, "Unexpected error"))
        }
    }
}
