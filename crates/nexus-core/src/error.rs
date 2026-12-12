//! Conversion of internal errors into protocol errors (API.md 4).
//!
//! Details such as Windows error codes go to the log, not to the client.

use nexus_db::DbError;
use nexus_filesystem::{FsError, PathError};
use nexus_protocol::{ErrorCode, NexusError};
use serde_json::json;

/// `ERROR_NOT_READY`, `ERROR_DEV_NOT_EXIST`, `ERROR_NO_SUCH_DEVICE` and
/// `ERROR_DEVICE_NOT_CONNECTED`: The drive was removed while it was used.
const DRIVE_REMOVED: [i32; 4] = [21, 55, 433, 1167];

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
        FsError::AlreadyExists => ErrorCode::AlreadyExists,
        FsError::NoRecycleBin => {
            return NexusError::new(ErrorCode::NotSupported, error.to_string())
                .with_details(json!({ "reason": "no_recycle_bin" }));
        }
        FsError::CrossVolume => {
            return NexusError::new(ErrorCode::InvalidArgument, error.to_string())
                .with_details(json!({ "reason": "cross_volume" }));
        }
        FsError::DiskFull => {
            return NexusError::new(ErrorCode::IoError, error.to_string())
                .with_details(json!({ "reason": "disk_full" }));
        }
        FsError::TooLarge => ErrorCode::TooLarge,
        FsError::NotAChild | FsError::NotADirectory | FsError::NotAFile => {
            ErrorCode::InvalidArgument
        }
        FsError::NotAllowed => {
            return NexusError::new(ErrorCode::InvalidArgument, error.to_string())
                .with_details(json!({ "reason": "blocked_type" }));
        }
        FsError::AccessDenied | FsError::NameNotUnicode => ErrorCode::IoError,
        FsError::Injected => ErrorCode::Internal,
        FsError::Io(source) => {
            tracing::warn!(?source, "file system error");
            let code = source.raw_os_error();
            if code.is_some_and(|code| DRIVE_REMOVED.contains(&code)) {
                return root_offline();
            }
            return NexusError::new(ErrorCode::IoError, "Windows reported an error");
        }
    };
    NexusError::new(code, error.to_string())
}

pub(crate) fn root_offline() -> NexusError {
    NexusError::new(
        ErrorCode::RootOffline,
        "The drive of the storage root is not available",
    )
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

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn removed_drives_are_offline() {
        for code in DRIVE_REMOVED {
            let error = fs_error(io::Error::from_raw_os_error(code).into());
            assert_eq!(error.code, ErrorCode::RootOffline);
            assert!(error.retryable);
        }
        // ERROR_CRC
        let error = fs_error(io::Error::from_raw_os_error(23).into());
        assert_eq!(error.code, ErrorCode::IoError);
    }
}
