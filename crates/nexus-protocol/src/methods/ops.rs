//! Types for `ops.history`, `ops.get` and `ops.undo` (API.md 5, S5-06).

use serde::{Deserialize, Serialize};

use crate::ids::{FileId, OperationId, RootId};
use crate::methods::files::{OperationActionDto, OperationItemStatusDto, OperationStatusDto};

/// What an operation does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationKindDto {
    /// A new file.
    CreateFile,
    /// A new folder.
    CreateDir,
    /// New content for an existing file, with a snapshot.
    Edit,
    /// A new or changed file whose history is not kept.
    Write,
    /// A new name in the same folder.
    Rename,
    /// Another folder.
    Move,
    /// A copy.
    Copy,
    /// The recycle bin.
    Delete,
    /// The reversal of an earlier operation.
    Undo,
}

/// One operation in the history, without its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OperationSummaryDto {
    /// The recorded operation.
    pub op_id: OperationId,
    /// What the operation does.
    pub kind: OperationKindDto,
    /// Its status.
    pub status: OperationStatusDto,
    /// Caller, for example `user:desktop`.
    pub principal: String,
    /// The storage root the operation worked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_id: Option<RootId>,
    /// Human-readable summary.
    pub summary: String,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Start time in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    /// End time in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<i64>,
    /// Stable error code of a failed operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// The operation that this one reverses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_of: Option<OperationId>,
    /// The operation that reversed this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_by: Option<OperationId>,
}

/// One step of an operation as the caller sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OperationItemDetailDto {
    /// Position of the step, starting at 0.
    pub seq: i64,
    /// What the step does.
    pub action: OperationActionDto,
    /// Final status of the step.
    pub status: OperationItemStatusDto,
    /// Stable identifier of the entry, when it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_uid: Option<FileId>,
    /// Source path at the time of the operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_path: Option<String>,
    /// Target path at the time of the operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst_path: Option<String>,
    /// Stable code of a failed step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Snapshot that allows an undo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
}

/// One operation with its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OperationDetailDto {
    /// The operation itself.
    #[serde(flatten)]
    pub operation: OperationSummaryDto,
    /// Every step, in order.
    pub items: Vec<OperationItemDetailDto>,
}

/// Parameters for `ops.history`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsHistoryParams {
    /// Only operations of this caller. `user:*` may ask for any caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal: Option<String>,
    /// Only operations in this status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<OperationStatusDto>,
    /// Only operations created at or after this time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<i64>,
    /// Only operations created at or before this time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<i64>,
    /// Maximum number of operations, 1 to 1000. Defaults to 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page. The other parameters must stay the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Result of `ops.history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OpsHistoryResult {
    /// Operations, newest first.
    pub operations: Vec<OperationSummaryDto>,
    /// Cursor for the next page, or `null` on the last page.
    pub next_cursor: Option<String>,
}

/// Parameters for `ops.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsGetParams {
    /// The operation.
    pub op_id: OperationId,
}

/// Result of `ops.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OpsGetResult {
    /// The operation with its steps.
    pub operation: OperationDetailDto,
}

/// Parameters for `ops.undo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsUndoParams {
    /// The operation to reverse.
    pub op_id: OperationId,
    /// Only plan the undo without changing anything.
    #[serde(default)]
    pub dry_run: bool,
    /// Optional explanation by an agent, at most 500 characters (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
