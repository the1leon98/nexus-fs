//! Access control for storage roots (SECURITY.md 3).

use nexus_protocol::{ErrorCode, NexusError, RootId};

use crate::context::RequestContext;
use crate::error::Result;

/// What a caller wants to do inside a storage root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Permission {
    /// List folders and read files.
    Read,
    /// Search the index of the root.
    Search,
    /// Create files and folders.
    Create,
    /// Change the content of existing files.
    Modify,
    /// Rename and move entries.
    Move,
    /// Move entries into the recycle bin.
    Delete,
}

/// Checks whether the caller has a permission in a storage root.
///
/// The user may do everything. There are no grants for agents yet, so they are always denied.
///
/// # Errors
/// Returns `PERMISSION_DENIED` without revealing whether the root exists.
pub(crate) fn authorize(
    context: &RequestContext,
    root_id: RootId,
    permission: Permission,
) -> Result<()> {
    if context.principal.is_user() {
        return Ok(());
    }
    tracing::info!(principal = %context.principal, %root_id, ?permission, "access denied");
    Err(denied())
}

pub(crate) fn denied() -> NexusError {
    NexusError::new(
        ErrorCode::PermissionDenied,
        "The caller has no permission for this storage root",
    )
}
