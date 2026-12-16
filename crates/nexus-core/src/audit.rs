//! Entries for the audit log (SECURITY.md 10).

use std::time::{SystemTime, UNIX_EPOCH};

use nexus_db::SqliteConnection;
use nexus_db::repo::audit::{
    self, AuditEvent, AuditEventType as DbAuditEventType, AuditFilter, NewAuditEvent,
};
use nexus_protocol::{
    AuditEventDto, AuditEventTypeDto, AuditListParams, AuditListResult, ErrorCode, NexusError,
    Request, RootId,
};
use serde_json::{Value, json};

use crate::Core;
use crate::base64;
use crate::context::RequestContext;
use crate::error::{Result, db_error};

const DEFAULT_AUDIT_LIMIT: u32 = 200;
const MAX_AUDIT_LIMIT: u32 = 1000;
const AUDIT_CURSOR_VERSION: u8 = 1;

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
        event_type: DbAuditEventType::RootChanged,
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
        DbAuditEventType::SettingsChanged,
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
    record(
        conn,
        context,
        DbAuditEventType::TagsChanged,
        target,
        details,
    )
    .await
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
    record(conn, context, DbAuditEventType::UiChanged, target, details).await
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
    record(
        conn,
        context,
        DbAuditEventType::GrantChanged,
        target,
        details,
    )
    .await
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
        event_type: DbAuditEventType::PermissionDenied,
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

/// The audit description of one agent tool call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolCallInfo {
    /// MCP tool name, or the protocol method when no tool name is known.
    pub tool: &'static str,
    /// Protocol method that was called.
    pub method: &'static str,
    /// Parameters without file contents, reason text or other untrusted payloads.
    pub params: Value,
}

/// Describes an agent request for the `tool_call` audit event.
pub(crate) fn tool_call_info(request: &Request) -> ToolCallInfo {
    let method = request.method_name();
    let dry_run = matches!(
        request,
        Request::FilesCreate(params) if params.dry_run
    ) || matches!(request, Request::FilesEdit(params) if params.dry_run)
        || matches!(request, Request::FilesRename(params) if params.dry_run)
        || matches!(request, Request::FilesMove(params) if params.dry_run)
        || matches!(request, Request::FilesCopy(params) if params.dry_run)
        || matches!(request, Request::FilesDelete(params) if params.dry_run)
        || matches!(request, Request::OpsUndo(params) if params.dry_run);
    let tool = if dry_run {
        "preview_operation"
    } else {
        match request {
            Request::RootsList(_) => "list_roots",
            Request::FilesList(_) => "list_directory",
            Request::SearchFiles(_) => "search_files",
            Request::SearchContent(_) => "search_content",
            Request::FilesGetMetadata(_) => "get_metadata",
            Request::FilesRead(_) => "read_file",
            Request::FilesCreate(_) => "create_file",
            Request::FilesEdit(_) => "edit_file",
            Request::FilesMove(_) => "move_file",
            Request::OpsGet(_) => "get_operation",
            Request::OpsUndo(_) => "undo_operation",
            Request::ProjectsGetContext(_) => "get_project_context",
            other => other.method_name(),
        }
    };
    ToolCallInfo {
        tool,
        method,
        params: params_summary(request),
    }
}

fn reason_length(reason: Option<&str>) -> Option<usize> {
    reason.map(|text| text.chars().count())
}

fn params_summary(request: &Request) -> Value {
    match request {
        Request::RootsList(_) | Request::SessionHello(_) => json!({}),
        Request::FilesList(params) => json!({
            "root_id": params.root_id,
            "rel_path": params.rel_path,
            "sort": params.sort,
            "order": params.order,
            "filter": params.filter,
            "limit": params.limit,
            "has_cursor": params.cursor.is_some(),
        }),
        Request::FilesGetMetadata(params) => json!({
            "target": params.target,
            "include_hash": params.include_hash,
        }),
        Request::FilesRead(params) => json!({
            "target": params.target,
            "offset": params.offset,
            "max_bytes": params.max_bytes,
            "encoding": params.encoding,
        }),
        Request::FilesCreate(params) => json!({
            "target": params.target,
            "kind": params.kind,
            "conflict": params.conflict,
            "content_bytes": params.content.as_ref().map(|content| content.len()),
            "reason_length": reason_length(params.reason.as_deref()),
            "dry_run": params.dry_run,
        }),
        Request::FilesEdit(params) => json!({
            "target": params.target,
            "expected_hash": params.expected_hash,
            "edits": params.edits.len(),
            "replace_all_bytes": params.replace_all.as_ref().map(|content| content.len()),
            "reason_length": reason_length(params.reason.as_deref()),
            "dry_run": params.dry_run,
        }),
        Request::FilesRename(params) => json!({
            "target": params.target,
            "new_name": params.new_name,
            "reason_length": reason_length(params.reason.as_deref()),
            "dry_run": params.dry_run,
        }),
        Request::FilesMove(params) => json!({
            "targets": params.targets,
            "target_dir": params.target_dir,
            "conflict": params.conflict,
            "reason_length": reason_length(params.reason.as_deref()),
            "dry_run": params.dry_run,
        }),
        Request::FilesCopy(params) => json!({
            "targets": params.targets,
            "target_dir": params.target_dir,
            "conflict": params.conflict,
            "reason_length": reason_length(params.reason.as_deref()),
            "dry_run": params.dry_run,
        }),
        Request::FilesDelete(params) => json!({
            "targets": params.targets,
            "dry_run": params.dry_run,
        }),
        Request::OpsGet(params) => json!({ "op_id": params.op_id }),
        Request::OpsUndo(params) => json!({
            "op_id": params.op_id,
            "dry_run": params.dry_run,
            "reason_length": reason_length(params.reason.as_deref()),
        }),
        Request::SearchFiles(params) => json!({
            "query": params.query,
            "root_ids": params.root_ids,
            "filter": params.filter,
            "sort": params.sort,
            "order": params.order,
            "limit": params.limit,
            "has_cursor": params.cursor.is_some(),
        }),
        Request::SearchContent(params) => json!({
            "query": params.query,
            "root_ids": params.root_ids,
            "filter": params.filter,
            "limit": params.limit,
            "has_cursor": params.cursor.is_some(),
        }),
        Request::ProjectsGetContext(params) => json!({
            "project_id": params.project_id,
            "limit": params.limit,
            "has_cursor": params.cursor.is_some(),
        }),
        other => json!({ "method": other.method_name() }),
    }
}

/// Records one agent tool call with tool name, parameters without content and result code.
///
/// The write is best-effort so that a failing audit write cannot change the tool result; a
/// read-only core logs instead of writing.
pub(crate) async fn record_tool_call(
    core: &Core,
    context: &RequestContext,
    info: &ToolCallInfo,
    result_code: &str,
) {
    if core.is_readonly() {
        tracing::info!(
            principal = %context.principal,
            tool = info.tool,
            method = info.method,
            result_code,
            "tool call (read-only core, no audit entry)"
        );
        return;
    }
    let event = NewAuditEvent {
        ts: now_ms(),
        principal: context.principal.to_string(),
        event_type: DbAuditEventType::ToolCall,
        op_id: None,
        target: Some(info.tool.to_owned()),
        details: Some(json!({
            "tool": info.tool,
            "method": info.method,
            "params": info.params,
            "result_code": result_code,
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
        tracing::warn!(?error, "could not write the tool_call audit event");
    }
}

fn event_type_dto(event_type: DbAuditEventType) -> AuditEventTypeDto {
    match event_type {
        DbAuditEventType::ToolCall => AuditEventTypeDto::ToolCall,
        DbAuditEventType::OpExecuted => AuditEventTypeDto::OpExecuted,
        DbAuditEventType::OpFailed => AuditEventTypeDto::OpFailed,
        DbAuditEventType::PermissionDenied => AuditEventTypeDto::PermissionDenied,
        DbAuditEventType::ApprovalDecided => AuditEventTypeDto::ApprovalDecided,
        DbAuditEventType::SettingsChanged => AuditEventTypeDto::SettingsChanged,
        DbAuditEventType::TagsChanged => AuditEventTypeDto::TagsChanged,
        DbAuditEventType::UiChanged => AuditEventTypeDto::UiChanged,
        DbAuditEventType::GrantChanged => AuditEventTypeDto::GrantChanged,
        DbAuditEventType::ProviderUsed => AuditEventTypeDto::ProviderUsed,
        DbAuditEventType::CloudTransfer => AuditEventTypeDto::CloudTransfer,
        DbAuditEventType::RootChanged => AuditEventTypeDto::RootChanged,
        DbAuditEventType::Recovery => AuditEventTypeDto::Recovery,
    }
}

fn event_type_from_dto(event_type: AuditEventTypeDto) -> DbAuditEventType {
    match event_type {
        AuditEventTypeDto::ToolCall => DbAuditEventType::ToolCall,
        AuditEventTypeDto::OpExecuted => DbAuditEventType::OpExecuted,
        AuditEventTypeDto::OpFailed => DbAuditEventType::OpFailed,
        AuditEventTypeDto::PermissionDenied => DbAuditEventType::PermissionDenied,
        AuditEventTypeDto::ApprovalDecided => DbAuditEventType::ApprovalDecided,
        AuditEventTypeDto::SettingsChanged => DbAuditEventType::SettingsChanged,
        AuditEventTypeDto::TagsChanged => DbAuditEventType::TagsChanged,
        AuditEventTypeDto::UiChanged => DbAuditEventType::UiChanged,
        AuditEventTypeDto::GrantChanged => DbAuditEventType::GrantChanged,
        AuditEventTypeDto::ProviderUsed => DbAuditEventType::ProviderUsed,
        AuditEventTypeDto::CloudTransfer => DbAuditEventType::CloudTransfer,
        AuditEventTypeDto::RootChanged => DbAuditEventType::RootChanged,
        AuditEventTypeDto::Recovery => DbAuditEventType::Recovery,
    }
}

fn event_dto(event: AuditEvent) -> AuditEventDto {
    AuditEventDto {
        event_id: event.event_id,
        ts: event.event.ts,
        principal: event.event.principal,
        event_type: event_type_dto(event.event.event_type),
        op_id: event.event.op_id,
        target: event.event.target,
        details: event.event.details,
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct AuditCursor {
    v: u8,
    event_id: i64,
}

fn write_audit_cursor(event_id: i64) -> String {
    let cursor = AuditCursor {
        v: AUDIT_CURSOR_VERSION,
        event_id,
    };
    let json = serde_json::to_vec(&cursor).unwrap_or_default();
    base64::encode(&json)
}

fn parse_audit_cursor(text: &str) -> Result<i64> {
    let bytes = base64::decode(text).ok_or_else(|| audit_invalid("The cursor is invalid"))?;
    let cursor: AuditCursor =
        serde_json::from_slice(&bytes).map_err(|_| audit_invalid("The cursor is invalid"))?;
    if cursor.v != AUDIT_CURSOR_VERSION {
        return Err(audit_invalid("The cursor belongs to an older format"));
    }
    Ok(cursor.event_id)
}

fn audit_invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}

/// `audit.list` (only `user:desktop`, enforced by the dispatcher).
pub(crate) async fn list_events(
    core: &Core,
    _context: &RequestContext,
    params: AuditListParams,
) -> Result<AuditListResult> {
    let limit = params.limit.unwrap_or(DEFAULT_AUDIT_LIMIT);
    if !(1..=MAX_AUDIT_LIMIT).contains(&limit) {
        return Err(audit_invalid("The limit must be between 1 and 1000"));
    }
    let before = params
        .cursor
        .as_deref()
        .map(parse_audit_cursor)
        .transpose()?;
    let filter = AuditFilter {
        principal: params.principal,
        event_type: params.event_type.map(event_type_from_dto),
        created_after: params.created_after,
        created_before: params.created_before,
    };
    let mut rows = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        audit::list_filtered(&mut conn, &filter, before, limit.saturating_add(1))
            .await
            .map_err(db_error)?
    };
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next_cursor = if has_more {
        rows.last().map(|event| write_audit_cursor(event.event_id))
    } else {
        None
    };
    Ok(AuditListResult {
        events: rows.into_iter().map(event_dto).collect(),
        next_cursor,
    })
}

async fn record(
    conn: &mut SqliteConnection,
    context: &RequestContext,
    event_type: DbAuditEventType,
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
