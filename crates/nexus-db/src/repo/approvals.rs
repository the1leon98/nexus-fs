//! Table `approvals`: human decisions for agent operations (DATABASE.md 6.11).
//!
//! The table is created by migration 0005 and first used in S6-05.

use nexus_protocol::OperationId;
use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::{json_column, parse_uuid};
use crate::error::Result;

/// Risk classification of an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
pub enum ApprovalRisk {
    /// Small, reversible change.
    Low,
    /// Normal change.
    Medium,
    /// Large or unusual change.
    High,
}

/// Lifecycle of an approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
pub enum ApprovalStatus {
    /// Waits for a human decision.
    Pending,
    /// Approved.
    Approved,
    /// Rejected.
    Rejected,
    /// Expired after its deadline.
    Expired,
}

/// A new row of `approvals`.
#[derive(Debug, Clone)]
pub struct NewApproval {
    /// Identifier.
    pub approval_id: String,
    /// Operation that needs approval.
    pub op_id: OperationId,
    /// Agent principal that asked.
    pub requested_by: String,
    /// Risk classification.
    pub risk: ApprovalRisk,
    /// Diff summary, paths and sizes as JSON.
    pub preview: Value,
    /// Deadline in Unix milliseconds.
    pub expires_at: i64,
    /// Creation time.
    pub created_at: i64,
}

/// A row of `approvals`.
#[derive(Debug, Clone, PartialEq)]
pub struct Approval {
    /// Identifier.
    pub approval_id: String,
    /// Operation that needs approval.
    pub op_id: OperationId,
    /// Agent principal that asked.
    pub requested_by: String,
    /// Risk classification.
    pub risk: ApprovalRisk,
    /// Diff summary as JSON.
    pub preview: Value,
    /// Current status.
    pub status: ApprovalStatus,
    /// Human principal that decided, if any.
    pub decided_by: Option<String>,
    /// Decision time, if any.
    pub decided_at: Option<i64>,
    /// Deadline.
    pub expires_at: i64,
    /// Creation time.
    pub created_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for Approval {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            approval_id: row.try_get("approval_id")?,
            op_id: OperationId::from_uuid(parse_uuid("op_id", row.try_get("op_id")?)?),
            requested_by: row.try_get("requested_by")?,
            risk: row.try_get("risk")?,
            preview: json_column(row, "preview_json")?.unwrap_or(Value::Null),
            status: row.try_get("status")?,
            decided_by: row.try_get("decided_by")?,
            decided_at: row.try_get("decided_at")?,
            expires_at: row.try_get("expires_at")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

/// Inserts a pending approval.
///
/// # Errors
/// Fails if a constraint is violated, for example an operation that already has an approval.
pub async fn insert(conn: &mut SqliteConnection, approval: &NewApproval) -> Result<()> {
    sqlx::query(
        "INSERT INTO approvals (approval_id, op_id, requested_by, risk, preview_json, status, \
         expires_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7)",
    )
    .bind(&approval.approval_id)
    .bind(approval.op_id.to_string())
    .bind(&approval.requested_by)
    .bind(approval.risk)
    .bind(approval.preview.to_string())
    .bind(approval.expires_at)
    .bind(approval.created_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one approval.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, approval_id: &str) -> Result<Option<Approval>> {
    Ok(
        sqlx::query_as("SELECT * FROM approvals WHERE approval_id = ?1")
            .bind(approval_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns the approval of an operation.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get_by_op(
    conn: &mut SqliteConnection,
    op_id: OperationId,
) -> Result<Option<Approval>> {
    Ok(sqlx::query_as("SELECT * FROM approvals WHERE op_id = ?1")
        .bind(op_id.to_string())
        .fetch_optional(conn)
        .await?)
}

/// Returns all pending approvals, oldest first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn pending(conn: &mut SqliteConnection) -> Result<Vec<Approval>> {
    Ok(sqlx::query_as(
        "SELECT * FROM approvals WHERE status = 'pending' ORDER BY created_at, approval_id",
    )
    .fetch_all(conn)
    .await?)
}

/// Returns pending approvals whose deadline is at or before `now`.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn due_for_expiry(conn: &mut SqliteConnection, now: i64) -> Result<Vec<Approval>> {
    Ok(sqlx::query_as(
        "SELECT * FROM approvals WHERE status = 'pending' AND expires_at <= ?1 \
         ORDER BY expires_at, approval_id",
    )
    .bind(now)
    .fetch_all(conn)
    .await?)
}

/// Marks a pending approval as expired. Returns `false` if it was not pending.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn expire(conn: &mut SqliteConnection, approval_id: &str, at: i64) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE approvals SET status = 'expired', decided_by = NULL, decided_at = ?2 \
         WHERE approval_id = ?1 AND status = 'pending'",
    )
    .bind(approval_id)
    .bind(at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Rejects a pending approval because the profile or a required right was revoked.
///
/// `decided_by` stays `NULL` because no human made this decision (S6-08). Returns `false` if the
/// approval is not pending anymore.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn revoke(conn: &mut SqliteConnection, approval_id: &str, at: i64) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE approvals SET status = 'rejected', decided_by = NULL, decided_at = ?2 \
         WHERE approval_id = ?1 AND status = 'pending'",
    )
    .bind(approval_id)
    .bind(at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Stores a decision on a pending approval. Returns `false` if the approval is not pending.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn decide(
    conn: &mut SqliteConnection,
    approval_id: &str,
    status: ApprovalStatus,
    decided_by: &str,
    decided_at: i64,
) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE approvals SET status = ?2, decided_by = ?3, decided_at = ?4 \
         WHERE approval_id = ?1 AND status = 'pending'",
    )
    .bind(approval_id)
    .bind(status)
    .bind(decided_by)
    .bind(decided_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}
