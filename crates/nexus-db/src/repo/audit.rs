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

impl AuditEventType {
    /// Database spelling of the event type.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ToolCall => "tool_call",
            Self::OpExecuted => "op_executed",
            Self::OpFailed => "op_failed",
            Self::PermissionDenied => "permission_denied",
            Self::ApprovalDecided => "approval_decided",
            Self::SettingsChanged => "settings_changed",
            Self::TagsChanged => "tags_changed",
            Self::UiChanged => "ui_changed",
            Self::GrantChanged => "grant_changed",
            Self::ProviderUsed => "provider_used",
            Self::CloudTransfer => "cloud_transfer",
            Self::RootChanged => "root_changed",
            Self::Recovery => "recovery",
        }
    }

    /// Parses a stored event type.
    #[must_use]
    pub fn from_db_str(text: &str) -> Option<Self> {
        match text {
            "tool_call" => Some(Self::ToolCall),
            "op_executed" => Some(Self::OpExecuted),
            "op_failed" => Some(Self::OpFailed),
            "permission_denied" => Some(Self::PermissionDenied),
            "approval_decided" => Some(Self::ApprovalDecided),
            "settings_changed" => Some(Self::SettingsChanged),
            "tags_changed" => Some(Self::TagsChanged),
            "ui_changed" => Some(Self::UiChanged),
            "grant_changed" => Some(Self::GrantChanged),
            "provider_used" => Some(Self::ProviderUsed),
            "cloud_transfer" => Some(Self::CloudTransfer),
            "root_changed" => Some(Self::RootChanged),
            "recovery" => Some(Self::Recovery),
            _ => None,
        }
    }
}

/// Filter for [`list_filtered`]. All set fields must match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
    /// Only events of this caller.
    pub principal: Option<String>,
    /// Only events of this type.
    pub event_type: Option<AuditEventType>,
    /// Only events at or after this time.
    pub created_after: Option<i64>,
    /// Only events at or before this time.
    pub created_before: Option<i64>,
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
    list_filtered(conn, &AuditFilter::default(), before, limit).await
}

/// Returns up to `limit` events matching `filter`, newest first.
///
/// Pass the last `event_id` of a page as `before` to get the next page.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list_filtered(
    conn: &mut SqliteConnection,
    filter: &AuditFilter,
    before: Option<i64>,
    limit: u32,
) -> Result<Vec<AuditEvent>> {
    let event_type = filter.event_type.map(AuditEventType::as_str);
    Ok(sqlx::query_as(
        "SELECT * FROM audit_events \
         WHERE (?1 IS NULL OR event_id < ?1) \
           AND (?2 IS NULL OR principal = ?2) \
           AND (?3 IS NULL OR event_type = ?3) \
           AND (?4 IS NULL OR ts >= ?4) \
           AND (?5 IS NULL OR ts <= ?5) \
         ORDER BY event_id DESC LIMIT ?6",
    )
    .bind(before)
    .bind(filter.principal.as_deref())
    .bind(event_type)
    .bind(filter.created_after)
    .bind(filter.created_before)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}
