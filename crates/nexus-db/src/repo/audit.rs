//! Table `audit_events`: append-only log. Never store file contents or secrets.

use nexus_protocol::OperationId;
use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::{json_column, parse_uuid};
use crate::error::Result;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum AuditEventType {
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
    /// A permission grant was changed.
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

/// An event that has not been stored yet.
#[derive(Debug, Clone, PartialEq)]
pub struct NewAuditEvent {
    /// Time of the event.
    pub ts: i64,
    /// Caller, for example `user:desktop`.
    pub principal: String,
    /// What happened.
    pub event_type: AuditEventType,
    /// Related operation.
    pub op_id: Option<OperationId>,
    /// Path or object identifier.
    pub target: Option<String>,
    /// Additional data.
    pub details: Option<Value>,
}

/// A row of `audit_events`.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEvent {
    /// Sequential identifier.
    pub event_id: i64,
    /// The recorded event.
    pub event: NewAuditEvent,
}

impl<'r> FromRow<'r, SqliteRow> for AuditEvent {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let op_id = row
            .try_get::<Option<&str>, _>("op_id")?
            .map(|text| parse_uuid("op_id", text).map(OperationId::from_uuid))
            .transpose()?;
        Ok(Self {
            event_id: row.try_get("event_id")?,
            event: NewAuditEvent {
                ts: row.try_get("ts")?,
                principal: row.try_get("principal")?,
                event_type: row.try_get("event_type")?,
                op_id,
                target: row.try_get("target")?,
                details: json_column(row, "details_json")?,
            },
        })
    }
}

/// Appends an event and returns its identifier.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn insert(conn: &mut SqliteConnection, event: &NewAuditEvent) -> Result<i64> {
    let result = sqlx::query(
        "INSERT INTO audit_events (ts, principal, event_type, op_id, target, details_json) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )
    .bind(event.ts)
    .bind(&event.principal)
    .bind(event.event_type)
    .bind(event.op_id.map(|id| id.to_string()))
    .bind(&event.target)
    .bind(event.details.as_ref().map(Value::to_string))
    .execute(conn)
    .await?;
    Ok(result.last_insert_rowid())
}

/// Returns up to `limit` events, newest first.
///
/// Pass the last `event_id` of a page as `before` to get the next page.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(
    conn: &mut SqliteConnection,
    before: Option<i64>,
    limit: u32,
) -> Result<Vec<AuditEvent>> {
    Ok(sqlx::query_as(
        "SELECT * FROM audit_events WHERE ?1 IS NULL OR event_id < ?1 \
         ORDER BY event_id DESC LIMIT ?2",
    )
    .bind(before)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}
