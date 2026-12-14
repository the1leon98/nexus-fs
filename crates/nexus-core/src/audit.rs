//! Entries for the audit log (SECURITY.md 10).

use std::time::{SystemTime, UNIX_EPOCH};

use nexus_db::SqliteConnection;
use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};
use nexus_protocol::RootId;
use serde_json::{Value, json};

use crate::Core;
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
    record(
        conn,
        context,
        AuditEventType::SettingsChanged,
        key,
        serde_json::json!({ "value": value }),
    )
    .await
}

/// Records a changed tag or tag assignment.
///
/// Call it in the same transaction as the tag change.
pub(crate) async fn tags_changed(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    target: String,
    details: Value,
) -> nexus_db::Result<()> {
    record(conn, context, AuditEventType::TagsChanged, target, details).await
}

/// Records a change to folder colours, pins or recently opened entries.
///
/// Call it in the same transaction as the interface data.
pub(crate) async fn ui_changed(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    target: String,
    details: Value,
) -> nexus_db::Result<()> {
    record(conn, context, AuditEventType::UiChanged, target, details).await
}

/// Records a change to profiles or permission grants.
///
/// Call it in the same transaction as the change.
pub(crate) async fn grant_changed(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    target: String,
    details: Value,
) -> nexus_db::Result<()> {
    record(conn, context, AuditEventType::GrantChanged, target, details).await
}

/// Records a denied request with principal, method, root and required permission.
///
/// Never stores file names, paths or contents. The write is best-effort so that a failing audit
/// write cannot turn a denial into another error; a read-only core cannot write and logs instead.
pub(crate) async fn permission_denied(
    core: &Core,
    context: &RequestContext,
    method: &str,
    root_id: Option<RootId>,
    permission: Option<&'static str>,
) {
    if core.is_readonly() {
        tracing::info!(
            principal = %context.principal,
            method,
            root_id = ?root_id,
            permission = ?permission,
            "access denied (read-only core, no audit entry)"
        );
        return;
    }
    let event = NewAuditEvent {
        ts: now_ms(),
        principal: context.principal.to_string(),
        event_type: AuditEventType::PermissionDenied,
        op_id: None,
        target: root_id.map(|id| id.to_string()),
        details: Some(json!({
            "method": method,
            "root_id": root_id.map(|id| id.to_string()),
            "permission": permission,
        })),
    };
    let result = core
        .db
        .write(async |conn| {
            audit::insert(conn, &event).await?;
            Ok(())
        })
        .await;
    if let Err(error) = result {
        tracing::warn!(?error, "could not write the permission_denied audit event");
    }
}

async fn record(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    event_type: AuditEventType,
    target: String,
    details: Value,
) -> nexus_db::Result<()> {
    let event = NewAuditEvent {
        ts: now_ms(),
        principal: context.principal.to_string(),
        event_type,
        op_id: None,
        target: Some(target),
        details: Some(details),
    };
    audit::insert(conn, &event).await?;
    Ok(())
}
