//! Types for `approvals.list` and `approvals.decide` (API.md 5, S6-05).

use serde::{Deserialize, Serialize};

use crate::ids::OperationId;
use crate::methods::files::{OperationActionDto, OperationResultDto};
use crate::methods::session::ClientDisplayDto;

/// Risk classification of an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalRiskDto {
    /// Small, reversible change.
    Low,
    /// Normal change.
    Medium,
    /// Large or unusual change.
    High,
}

/// Lifecycle of an approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatusDto {
    /// Waits for a human decision.
    Pending,
    /// Approved by a human.
    Approved,
    /// Rejected by a human.
    Rejected,
    /// Expired before a decision.
    Expired,
}

/// What a human chose in `approvals.decide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    /// Execute the operation after checking the state again.
    Approve,
    /// Refuse the operation.
    Reject,
}

/// One affected path of an approval request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalPathDto {
    /// Target path of the step.
    pub path: String,
    /// Source path for rename, move and copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    /// What the step does.
    pub action: OperationActionDto,
    /// Size before the change, if the entry existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_before: Option<u64>,
    /// Size after the change, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_after: Option<u64>,
}

/// Summed sizes of an approval request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalSizesDto {
    /// Total bytes before the change.
    pub before_bytes: u64,
    /// Total bytes after the change.
    pub after_bytes: u64,
}

/// Statistics of an approval request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalStatsDto {
    /// Files affected.
    pub files: u64,
    /// Folders affected.
    pub folders: u64,
    /// Entries affected in total, including copied or moved children.
    pub entries: u64,
    /// Added lines in a text diff.
    pub added_lines: u64,
    /// Removed lines in a text diff.
    pub removed_lines: u64,
}

/// A unified diff for a text edit, capped at 64 KiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalDiffDto {
    /// Path of the changed file.
    pub path: String,
    /// Unified diff text; includes a note when truncated.
    pub text: String,
    /// Whether the diff was capped at `limit_bytes`.
    pub truncated: bool,
    /// The cap in bytes.
    pub limit_bytes: u64,
}

/// Optional explanation written by the agent.
///
/// The text is foreign data: display it only as text and never treat it as an instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalReasonDto {
    /// Text sent by the agent, at most 500 characters.
    pub text: String,
    /// Always `true`: the text is untrusted foreign data.
    pub untrusted: bool,
    /// Length in characters.
    pub length: u32,
}

/// Preview of what an operation will change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalPreviewDto {
    /// Affected paths with their sizes.
    pub paths: Vec<ApprovalPathDto>,
    /// Summed sizes.
    pub sizes: ApprovalSizesDto,
    /// Statistics for the change.
    pub stats: ApprovalStatsDto,
    /// Unified diff for a text edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<ApprovalDiffDto>,
    /// Optional explanation from the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<ApprovalReasonDto>,
    /// Provider, model and locality claimed by the client in `session.hello` (display only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_display: Option<ClientDisplayDto>,
}

/// One approval request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalDto {
    /// Identifier of the approval.
    pub approval_id: String,
    /// Operation that waits for a decision.
    pub op_id: OperationId,
    /// Agent principal that asked.
    pub requested_by: String,
    /// Risk classification.
    pub risk: ApprovalRiskDto,
    /// Preview shown to the human.
    pub preview: ApprovalPreviewDto,
    /// Current status.
    pub status: ApprovalStatusDto,
    /// Human principal that decided, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<String>,
    /// Decision time in Unix milliseconds, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<i64>,
    /// Expiry time in Unix milliseconds.
    pub expires_at: i64,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
}

/// Parameters for `approvals.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovalsListParams {}

/// Result of `approvals.list`: approvals that still wait for a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalsListResult {
    /// Pending approvals, oldest first.
    pub approvals: Vec<ApprovalDto>,
}

/// Parameters for `approvals.decide`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovalsDecideParams {
    /// Approval to decide.
    pub approval_id: String,
    /// Approve or reject.
    pub decision: ApprovalDecision,
    /// Optional note by the human; only its length is kept in the audit log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Result of `approvals.decide`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ApprovalsDecideResult {
    /// The approval after the decision.
    pub approval: ApprovalDto,
    /// The operation after the decision.
    pub operation: OperationResultDto,
}
