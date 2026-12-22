//! Entries for the audit log (SECURITY.md 10).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use nexus_db::SqliteConnection;
use nexus_db::repo::audit::{
    self, AuditEvent, AuditEventType as DbAuditEventType, AuditFilter, NewAuditEvent,
};
use nexus_filesystem::{
    EntryKind, FsError, Links, NormalizedPath, RootHandle, ScopedPath, canonical_dir, create_dir,
    read_dir, read_range, stat, write_new,
};
use nexus_protocol::{
    AuditEventDto, AuditEventTypeDto, AuditExportParams, AuditExportResult, AuditListParams,
    AuditListResult, DiagnosticsReportParams, DiagnosticsReportResult, ErrorCode, NexusError,
    Request, RootId, SettingsGetParams,
};
use serde_json::{Value, json};

use crate::Core;
use crate::base64;
use crate::context::RequestContext;
use crate::error::{Result, blocking, db_error, fs_error};

const DEFAULT_AUDIT_LIMIT: u32 = 200;
const MAX_AUDIT_LIMIT: u32 = 1000;
const AUDIT_CURSOR_VERSION: u8 = 1;
/// File written by `audit.export` inside the chosen folder.
pub(crate) const AUDIT_EXPORT_FILE: &str = "nexus-audit.jsonl";
/// Prefix of the timestamped folder written by `diagnostics.report` inside the chosen folder.
const REPORT_FOLDER_PREFIX: &str = "nexus-report-";
/// How many following seconds are tried when a report folder name is already taken.
const MAX_REPORT_FOLDER_ATTEMPTS: i64 = 3600;
/// Prefix of the daily log files of `nexusd`.
const LOG_FILE_PREFIX: &str = "nexusd.log";
/// At most this many of the newest log files go into a problem report.
const REPORT_MAX_LOG_FILES: usize = 3;
/// At most this many bytes are read from the end of each log file.
const REPORT_MAX_LOG_BYTES: usize = 1024 * 1024;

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

/// `audit.export` (only `user:desktop`, enforced by the dispatcher).
///
/// Uses the same filters as `audit.list`, writes one JSON object per line (no extra fields) and
/// never overwrites an existing file. With `dry_run`, only the file name and event count are
/// computed.
pub(crate) async fn export_events(
    core: &Core,
    _context: &RequestContext,
    params: AuditExportParams,
) -> Result<AuditExportResult> {
    let filter = AuditFilter {
        principal: params.principal,
        event_type: params.event_type.map(event_type_from_dto),
        created_after: params.created_after,
        created_before: params.created_before,
    };
    let rows = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        audit::list_filtered(&mut conn, &filter, None, u32::MAX)
            .await
            .map_err(db_error)?
    };
    let mut jsonl = String::new();
    for event in rows {
        let dto = event_dto(event);
        let line = serde_json::to_string(&dto).map_err(|_| serialization_error())?;
        jsonl.push_str(&line);
        jsonl.push('\n');
    }
    let event_count = u64::try_from(jsonl.lines().count()).unwrap_or(u64::MAX);
    let target_dir = params.target_dir;
    let dry_run = params.dry_run;
    blocking(move || {
        let (root, dir) = open_target_dir(&target_dir)?;
        if dry_run {
            ensure_absent(&root, AUDIT_EXPORT_FILE)?;
        } else {
            write_new(&dir, AUDIT_EXPORT_FILE, jsonl.as_bytes()).map_err(fs_error)?;
        }
        Ok(AuditExportResult {
            directory: dir.path().as_str().to_owned(),
            file_name: AUDIT_EXPORT_FILE.to_owned(),
            event_count,
            written: !dry_run,
        })
    })
    .await
}

/// `diagnostics.report` (only `user:desktop`, enforced by the dispatcher).
///
/// Writes a timestamped `nexus-report-<YYYYMMDD-HHMMSS>` folder (UTC, never a ZIP) with version,
/// Windows build, non-secret settings without the display name and the newest log files. Log
/// paths have the user profile replaced by `%USERPROFILE%`. Files are created only when missing
/// and never overwritten; nothing is sent anywhere.
pub(crate) async fn report(
    core: &Core,
    context: &RequestContext,
    params: DiagnosticsReportParams,
) -> Result<DiagnosticsReportResult> {
    let mut settings =
        crate::settings::get(core, context, SettingsGetParams { keys: None }).await?;
    settings
        .settings
        .retain(|setting| setting.key != crate::settings::USER_DISPLAY_NAME);
    let settings_json = serde_json::to_vec_pretty(&settings).map_err(|_| serialization_error())?;
    let version = core.config().server_version.clone();
    let windows_build = {
        let configured = core.config().windows_build.trim();
        if configured.is_empty() {
            "unknown".to_owned()
        } else {
            configured.to_owned()
        }
    };
    let generated_at = now_ms();
    let report_json = serde_json::to_vec_pretty(&json!({
        "version": version,
        "windows_build": windows_build,
        "generated_at": generated_at,
    }))
    .map_err(|_| serialization_error())?;
    let user_profile = std::env::var("USERPROFILE").ok();
    let logs = collect_recent_logs(&core.config().data_dir, user_profile).await?;
    let mut relative_files = vec!["report.json".to_owned(), "settings.json".to_owned()];
    for (name, _) in &logs {
        relative_files.push(format!("logs/{name}"));
    }
    let target_dir = params.target_dir;
    let dry_run = params.dry_run;
    let result_version = version;
    let result_windows_build = windows_build;
    blocking(move || {
        let (_root, dir) = open_target_dir(&target_dir)?;
        let folder_name = if dry_run {
            report_folder_name(generated_at, 0)
        } else {
            let (folder_name, report_dir) = create_report_dir(&dir, generated_at)?;
            write_report_package(&report_dir, &report_json, &settings_json, &logs)?;
            folder_name
        };
        let files = relative_files
            .iter()
            .map(|relative| format!("{folder_name}/{relative}"))
            .collect();
        Ok(DiagnosticsReportResult {
            directory: dir.path().as_str().to_owned(),
            folder_name,
            files,
            version: result_version,
            windows_build: result_windows_build,
            written: !dry_run,
        })
    })
    .await
}

/// Creates the timestamped report folder, trying the next free second when the name is taken.
fn create_report_dir(dir: &ScopedPath, timestamp_ms: i64) -> Result<(String, ScopedPath)> {
    for offset in 0..MAX_REPORT_FOLDER_ATTEMPTS {
        let name = report_folder_name(timestamp_ms, offset);
        match create_dir(dir, &name) {
            Ok(created) => return Ok((name, created)),
            Err(FsError::AlreadyExists) => continue,
            Err(error) => return Err(fs_error(error)),
        }
    }
    Err(NexusError::new(
        ErrorCode::AlreadyExists,
        "No free report folder name was found in the target folder",
    ))
}

/// Writes the files of a report package, never overwriting and naming the folder if a write stops.
fn write_report_package(
    report_dir: &ScopedPath,
    report_json: &[u8],
    settings_json: &[u8],
    logs: &[(String, Vec<u8>)],
) -> Result<()> {
    write_new(report_dir, "report.json", report_json)
        .map_err(fs_error)
        .map_err(|error| incomplete_report_error(report_dir, error))?;
    write_new(report_dir, "settings.json", settings_json)
        .map_err(fs_error)
        .map_err(|error| incomplete_report_error(report_dir, error))?;
    if !logs.is_empty() {
        let logs_dir = create_dir(report_dir, "logs")
            .map_err(fs_error)
            .map_err(|error| incomplete_report_error(report_dir, error))?;
        for (name, bytes) in logs {
            write_new(&logs_dir, name, bytes)
                .map_err(fs_error)
                .map_err(|error| incomplete_report_error(report_dir, error))?;
        }
    }
    Ok(())
}

/// Builds the folder name `nexus-report-<YYYYMMDD-HHMMSS>` (UTC), shifted by `offset_seconds`.
fn report_folder_name(timestamp_ms: i64, offset_seconds: i64) -> String {
    let seconds = timestamp_ms.div_euclid(1000).saturating_add(offset_seconds);
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = time / 3_600;
    let minute = (time % 3_600) / 60;
    let second = time % 60;
    format!("{REPORT_FOLDER_PREFIX}{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// Converts days since 1970-01-01 to a Gregorian calendar date (UTC).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// Adds the incomplete folder to the error message of a failed report write; nothing is deleted.
fn incomplete_report_error(folder: &ScopedPath, error: NexusError) -> NexusError {
    let message = format!(
        "The problem report could not be completed; the incomplete folder {} was left in place: {}",
        folder.path().as_str(),
        error.message
    );
    let mut wrapped = NexusError::new(error.code, message);
    wrapped.details = error.details;
    wrapped.retryable = error.retryable;
    wrapped
}

/// Opens a folder that the user chose in the folder dialog, following links in its path and then
/// resolving the folder itself without following links.
fn open_target_dir(target_dir: &str) -> Result<(RootHandle, ScopedPath)> {
    let normalized = NormalizedPath::parse(target_dir).map_err(|error| fs_error(error.into()))?;
    let canonical = canonical_dir(&normalized).map_err(fs_error)?;
    let root = RootHandle::open(&canonical).map_err(fs_error)?;
    let dir = root.scope("", Links::Deny).map_err(fs_error)?;
    Ok((root, dir))
}

/// Rejects an existing file or folder in the target folder, so exports never overwrite anything.
fn ensure_absent(root: &RootHandle, name: &str) -> Result<()> {
    match root.scope(name, Links::Deny) {
        Ok(_) => Err(NexusError::new(
            ErrorCode::AlreadyExists,
            format!("{name} already exists in the target folder"),
        )),
        Err(FsError::NotFound) => Ok(()),
        Err(error) => Err(fs_error(error)),
    }
}

fn serialization_error() -> NexusError {
    NexusError::new(ErrorCode::Internal, "The export could not be prepared")
}

/// Reads the newest log files of `nexusd`, bounded in count and size, and removes the user profile
/// from paths.
async fn collect_recent_logs(
    data_dir: &Path,
    user_profile: Option<String>,
) -> Result<Vec<(String, Vec<u8>)>> {
    let data_dir = data_dir.to_path_buf();
    blocking(move || {
        let logs_path = data_dir.join("logs");
        let Some(logs_text) = logs_path.to_str() else {
            return Ok(Vec::new());
        };
        let normalized =
            NormalizedPath::parse(logs_text).map_err(|error| fs_error(error.into()))?;
        let canonical = match canonical_dir(&normalized) {
            Ok(path) => path,
            Err(FsError::NotFound) => return Ok(Vec::new()),
            Err(error) => return Err(fs_error(error)),
        };
        let root = RootHandle::open(&canonical).map_err(fs_error)?;
        let dir = root.scope("", Links::Deny).map_err(fs_error)?;
        let mut candidates = Vec::new();
        for entry in read_dir(&dir).map_err(fs_error)? {
            let entry = entry.map_err(fs_error)?;
            if entry.kind == EntryKind::File && entry.name.starts_with(LOG_FILE_PREFIX) {
                candidates.push((entry.name, entry.modified_at));
            }
        }
        candidates.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| right.0.cmp(&left.0)));
        candidates.truncate(REPORT_MAX_LOG_FILES);
        let max_bytes = u64::try_from(REPORT_MAX_LOG_BYTES).unwrap_or(u64::MAX);
        let mut logs = Vec::new();
        for (name, _) in candidates {
            let file = root.child(&dir, &name).map_err(fs_error)?;
            let size = stat(&file).map_err(fs_error)?.size.unwrap_or(0);
            let offset = size.saturating_sub(max_bytes);
            let part = read_range(&file, offset, REPORT_MAX_LOG_BYTES).map_err(fs_error)?;
            let mut bytes = part.bytes;
            if offset > 0
                && let Some(newline) = bytes.iter().position(|byte| *byte == b'\n')
            {
                bytes.drain(..=newline);
            }
            let text = String::from_utf8_lossy(&bytes);
            let cleaned = sanitize_log_text(&text, user_profile.as_deref());
            logs.push((name, cleaned.into_bytes()));
        }
        Ok(logs)
    })
    .await
}

/// Replaces the user profile folder in log text with `%USERPROFILE%`, also in the forward-slash
/// and JSON-escaped forms.
fn sanitize_log_text(text: &str, user_profile: Option<&str>) -> String {
    let Some(profile) = user_profile
        .map(|value| value.trim_end_matches(['\\', '/']))
        .filter(|value| !value.is_empty())
    else {
        return text.to_owned();
    };
    let escaped = profile.replace('\\', "\\\\");
    let forward = profile.replace('\\', "/");
    let variants = [escaped, forward, profile.to_owned()];
    let mut cleaned = text.to_owned();
    for variant in variants {
        if !variant.is_empty() {
            cleaned = replace_ascii_case_insensitive(&cleaned, &variant, "%USERPROFILE%");
        }
    }
    cleaned
}

fn replace_ascii_case_insensitive(text: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    let needle_bytes = needle.as_bytes();
    let haystack = text.as_bytes();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    while index < haystack.len() {
        if index + needle_bytes.len() <= haystack.len()
            && haystack[index..index + needle_bytes.len()].eq_ignore_ascii_case(needle_bytes)
        {
            result.push_str(replacement);
            index += needle_bytes.len();
        } else if let Some(character) = text[index..].chars().next() {
            result.push(character);
            index += character.len_utf8();
        } else {
            break;
        }
    }
    result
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_folder_names_use_utc_timestamps() {
        assert_eq!(
            report_folder_name(1_797_897_600_000, 0),
            "nexus-report-20261222-000000"
        );
        assert_eq!(
            report_folder_name(1_709_251_199_000, 0),
            "nexus-report-20240229-235959"
        );
        assert_eq!(
            report_folder_name(1_797_897_600_000, 1),
            "nexus-report-20261222-000001"
        );
    }
}
