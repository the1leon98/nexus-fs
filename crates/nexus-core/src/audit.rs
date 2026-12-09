//! Entries for the audit log (SECURITY.md 10).

use std::time::{SystemTime, UNIX_EPOCH};

use nexus_db::SqliteConnection;
use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};
use serde_json::Value;

use crate::context::RequestContext;

/// Current time in Unix milliseconds.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

/// Records a change to a storage root.
///
/// Call it in the transaction of the change, so that neither exists without the other.
pub(crate) async fn root_changed(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    path: String,
    details: Value,
) -> nexus_db::Result<()> {
    let event = NewAuditEvent {
        ts: now_ms(),
        principal: context.principal.to_string(),
        event_type: AuditEventType::RootChanged,
        op_id: None,
        target: Some(path),
        details: Some(details),
    };
    audit::insert(conn, &event).await?;
    Ok(())
}

/// Records a changed setting.
///
/// Call it in the same transaction as the settings row.
pub(crate) async fn settings_changed(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    key: String,
    value: Value,
) -> nexus_db::Result<()> {
    let event = NewAuditEvent {
        ts: now_ms(),
        principal: context.principal.to_string(),
        event_type: AuditEventType::SettingsChanged,
        op_id: None,
        target: Some(key),
        details: Some(serde_json::json!({ "value": value })),
    };
    audit::insert(conn, &event).await?;
    Ok(())
}
