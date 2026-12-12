//! Protocol error codes and payloads (API.md 4).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// JSON-RPC error code used for every NEXUS application error (API.md 4).
pub const NEXUS_ERROR_CODE: i32 = -32000;

/// A stable NEXUS error code.
///
/// The wire representation is `SCREAMING_SNAKE_CASE` and matches the table in API.md 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// A parameter is missing, invalid, or unknown.
    InvalidArgument,
    /// The requested protocol version is not supported.
    UnsupportedVersion,
    /// A file, root, or operation does not exist.
    NotFound,
    /// The target exists and the conflict policy is `fail`.
    AlreadyExists,
    /// `expected_hash` does not match the current file content.
    Conflict,
    /// The path is syntactically invalid (reserved name, ADS, device path, ...).
    PathInvalid,
    /// The path is outside every allowed root, also after resolving links.
    PathOutsideRoot,
    /// The operation would follow a link or junction.
    ReparsePointDenied,
    /// The principal does not hold the required permission.
    PermissionDenied,
    /// The operation needs human approval before it may run.
    ApprovalRequired,
    /// A human rejected the operation.
    ApprovalRejected,
    /// The approval expired before a human decided.
    ApprovalExpired,
    /// Too many calls in a short period.
    RateLimited,
    /// The file is locked by another program or operation.
    Locked,
    /// The file or response exceeds a configured limit.
    TooLarge,
    /// A text operation was requested for binary content.
    BinaryContent,
    /// The file matches the sensitive-file protection list.
    SensitiveFile,
    /// The action is not supported in this version or on this volume.
    NotSupported,
    /// The root's volume is not available.
    RootOffline,
    /// A Windows I/O error occurred; the Win32 code is logged by the server.
    IoError,
    /// The state changed since the operation, or a snapshot is missing.
    UndoNotPossible,
    /// File content may not be sent to a cloud provider.
    CloudTransferDenied,
    /// An AI provider returned an error.
    ProviderError,
    /// The database schema is newer than this NEXUS version.
    SchemaTooNew,
    /// The server is shutting down.
    ShuttingDown,
    /// An unexpected internal error (a bug).
    Internal,
}

impl ErrorCode {
    /// Returns whether API.md 4 marks this code as retryable.
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::RateLimited
                | Self::Locked
                | Self::RootOffline
                | Self::IoError
                | Self::ProviderError
                | Self::ShuttingDown
        )
    }
}

/// A NEXUS protocol error.
///
/// Errors never contain secrets or file contents. Richer context belongs in `details` only
/// where API.md 4 documents it.
#[derive(
    Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, thiserror::Error,
)]
#[error("{code:?}: {message}")]
pub struct NexusError {
    /// The stable error code.
    pub code: ErrorCode,
    /// A human-readable message.
    pub message: String,
    /// Optional structured details; never contains secrets or file contents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    /// Whether the same request may succeed later.
    pub retryable: bool,
}

impl NexusError {
    /// Creates an error and derives `retryable` from its code.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
            retryable: code.is_retryable(),
        }
    }

    /// Attaches structured details to this error.
    #[must_use]
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// Builds the `data` object used inside a JSON-RPC error response (API.md 2).
    #[must_use]
    pub fn to_data(&self) -> NexusErrorData {
        NexusErrorData::from(self)
    }
}

/// The `data` object carried inside a JSON-RPC error response (API.md 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct NexusErrorData {
    /// The stable NEXUS error code.
    pub nexus_code: ErrorCode,
    /// Whether the same request may succeed later.
    pub retryable: bool,
    /// Optional structured details; never contains secrets or file contents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl From<&NexusError> for NexusErrorData {
    fn from(error: &NexusError) -> Self {
        Self {
            nexus_code: error.code,
            retryable: error.retryable,
            details: error.details.clone(),
        }
    }
}

impl From<NexusError> for NexusErrorData {
    fn from(error: NexusError) -> Self {
        Self {
            nexus_code: error.code,
            retryable: error.retryable,
            details: error.details,
        }
    }
}
