//! Types for `audit.list` (API.md 5, S6-08).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::OperationId;

/// Audit event types of the core (DATABASE.md 6.14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventTypeDto {
    /// A tool was called.
    ToolCall,
    /// An operation was executed.
    OpExecuted,
    /// An operation failed.
    OpFailed,
    /// Access was denied.
    PermissionDenied,
    /// An approval was decided.
    ApprovalDecided,
    /// Settings were changed.
    SettingsChanged,
    /// Tags or tag assignments were changed.
    TagsChanged,
    /// Folder colours, pins or recently opened entries were changed.
    UiChanged,
    /// A permission grant or profile was changed.
    GrantChanged,
    /// A provider was used.
    ProviderUsed,
    /// Data was sent to a cloud provider.
    CloudTransfer,
    /// A storage root was added, changed or removed.
    RootChanged,
    /// The database was recovered after a crash.
    Recovery,
}

/// One audit event as the desktop audit view sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AuditEventDto {
    /// Sequential identifier.
    pub event_id: i64,
    /// Event time in Unix milliseconds.
    pub ts: i64,
    /// Caller, for example `agent:coding-agent` or `user:desktop`.
    pub principal: String,
    /// What happened.
    pub event_type: AuditEventTypeDto,
    /// Related operation, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op_id: Option<OperationId>,
    /// Path or object identifier, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Structured details; never contains file contents or secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// Parameters for `audit.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditListParams {
    /// Only events of this caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal: Option<String>,
    /// Only events of this type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_type: Option<AuditEventTypeDto>,
    /// Only events at or after this time (Unix milliseconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<i64>,
    /// Only events at or before this time (Unix milliseconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<i64>,
    /// Maximum number of events, 1 to 1000. Defaults to 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page. The other parameters must stay the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Result of `audit.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AuditListResult {
    /// Audit events, newest first.
    pub events: Vec<AuditEventDto>,
    /// Cursor for the next page, or `null` on the last page.
    pub next_cursor: Option<String>,
}

/// Parameters for `audit.export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditExportParams {
    /// Existing folder that receives the JSONL file.
    pub target_dir: String,
    /// Only events of this caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal: Option<String>,
    /// Only events of this type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_type: Option<AuditEventTypeDto>,
    /// Only events at or after this time (Unix milliseconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<i64>,
    /// Only events at or before this time (Unix milliseconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<i64>,
    /// Only compute the file list and event count; write nothing.
    #[serde(default)]
    pub dry_run: bool,
}

/// Result of `audit.export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AuditExportResult {
    /// Canonical folder that receives the file.
    pub directory: String,
    /// Name of the exported file inside `directory`.
    pub file_name: String,
    /// Number of exported events.
    pub event_count: u64,
    /// Whether the file was written (`false` for a dry run).
    pub written: bool,
}
