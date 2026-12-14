//! `ops.history` and `ops.get` (API.md 5, S5-06).
//!
//! The history is read from the write-ahead protocol. `user:*` sees every caller; other principals
//! see only their own operations.

use nexus_db::repo::operations::{
    self, Operation, OperationCursor, OperationFilter, OperationItem, OperationKind,
    OperationStatus,
};
use nexus_protocol::{
    ErrorCode, NexusError, OperationDetailDto, OperationId, OperationItemDetailDto,
    OperationKindDto, OperationStatusDto, OperationSummaryDto, OpsGetParams, OpsGetResult,
    OpsHistoryParams, OpsHistoryResult,
};

use crate::Core;
use crate::base64;
use crate::context::RequestContext;
use crate::error::{Result, db_error};
use crate::permissions;

const DEFAULT_LIMIT: u32 = 200;
const MAX_LIMIT: u32 = 1000;
/// Version of the cursor format; older cursors are rejected.
const CURSOR_VERSION: u8 = 1;

/// `ops.history`
pub(crate) async fn history(
    core: &Core,
    context: &RequestContext,
    params: OpsHistoryParams,
    method: &'static str,
) -> Result<OpsHistoryResult> {
    let limit = params.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid("The limit must be between 1 and 1000"));
    }
    let own_principal = context.principal.to_string();
    let principal = if context.principal.is_user() {
        params.principal.as_deref()
    } else {
        if let Some(requested) = params.principal.as_deref()
            && requested != own_principal.as_str()
        {
            return Err(permissions::deny(core, context, method, None, None).await);
        }
        Some(own_principal.as_str())
    };
    let after = params.cursor.as_deref().map(parse_cursor).transpose()?;
    let filter = OperationFilter {
        status: params.status.map(status_from_dto),
        principal,
        created_after: params.created_after,
        created_before: params.created_before,
    };
    let mut rows = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        operations::list(&mut conn, &filter, after.as_ref(), limit.saturating_add(1))
            .await
            .map_err(db_error)?
    };
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let next_cursor = if has_more {
        rows.last().map(write_cursor)
    } else {
        None
    };
    Ok(OpsHistoryResult {
        operations: rows.iter().map(summary_dto).collect(),
        next_cursor,
    })
}

/// `ops.get`
pub(crate) async fn get(
    core: &Core,
    context: &RequestContext,
    params: OpsGetParams,
    method: &'static str,
) -> Result<OpsGetResult> {
    let (operation, items) = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        let operation = operations::get(&mut conn, params.op_id)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?;
        let items = operations::items(&mut conn, params.op_id)
            .await
            .map_err(db_error)?;
        (operation, items)
    };
    if !context.principal.is_user() && operation.principal != context.principal.to_string() {
        return Err(permissions::deny(core, context, method, operation.root_id, None).await);
    }
    Ok(OpsGetResult {
        operation: OperationDetailDto {
            operation: summary_dto(&operation),
            items: items.iter().map(item_dto).collect(),
        },
    })
}

fn summary_dto(operation: &Operation) -> OperationSummaryDto {
    OperationSummaryDto {
        op_id: operation.op_id,
        kind: kind_dto(operation.kind),
        status: status_dto(operation.status),
        principal: operation.principal.clone(),
        root_id: operation.root_id,
        summary: operation.summary.clone(),
        created_at: operation.created_at,
        started_at: operation.started_at,
        finished_at: operation.finished_at,
        error_code: operation.error_code.clone(),
        undo_of: operation.undo_of,
        undone_by: operation.undone_by,
    }
}

fn item_dto(item: &OperationItem) -> OperationItemDetailDto {
    OperationItemDetailDto {
        seq: item.seq,
        action: crate::files::write::action_dto(item.action),
        status: crate::files::write::item_status_dto(item.status),
        entry_uid: item.entry_uid,
        src_path: item.src_path.clone(),
        dst_path: item.dst_path.clone(),
        error_code: item.error_code.clone(),
        snapshot_id: item.snapshot_id.clone(),
    }
}

fn kind_dto(kind: OperationKind) -> OperationKindDto {
    match kind {
        OperationKind::CreateFile => OperationKindDto::CreateFile,
        OperationKind::CreateDir => OperationKindDto::CreateDir,
        OperationKind::Edit => OperationKindDto::Edit,
        OperationKind::Write => OperationKindDto::Write,
        OperationKind::Rename => OperationKindDto::Rename,
        OperationKind::Move => OperationKindDto::Move,
        OperationKind::Copy => OperationKindDto::Copy,
        OperationKind::Delete => OperationKindDto::Delete,
        OperationKind::Undo => OperationKindDto::Undo,
    }
}

pub(crate) fn status_dto(status: OperationStatus) -> OperationStatusDto {
    match status {
        OperationStatus::Previewed => OperationStatusDto::Previewed,
        OperationStatus::PendingApproval => OperationStatusDto::PendingApproval,
        OperationStatus::Approved => OperationStatusDto::Approved,
        OperationStatus::Running => OperationStatusDto::Running,
        OperationStatus::Succeeded => OperationStatusDto::Succeeded,
        OperationStatus::Failed => OperationStatusDto::Failed,
        OperationStatus::PartiallyFailed => OperationStatusDto::PartiallyFailed,
        OperationStatus::Rejected => OperationStatusDto::Rejected,
        OperationStatus::Expired => OperationStatusDto::Expired,
        OperationStatus::Undone => OperationStatusDto::Undone,
    }
}

fn status_from_dto(status: OperationStatusDto) -> OperationStatus {
    match status {
        OperationStatusDto::Previewed => OperationStatus::Previewed,
        OperationStatusDto::PendingApproval => OperationStatus::PendingApproval,
        OperationStatusDto::Approved => OperationStatus::Approved,
        OperationStatusDto::Running => OperationStatus::Running,
        OperationStatusDto::Succeeded => OperationStatus::Succeeded,
        OperationStatusDto::Failed => OperationStatus::Failed,
        OperationStatusDto::PartiallyFailed => OperationStatus::PartiallyFailed,
        OperationStatusDto::Rejected => OperationStatus::Rejected,
        OperationStatusDto::Expired => OperationStatus::Expired,
        OperationStatusDto::Undone => OperationStatus::Undone,
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Cursor {
    v: u8,
    created_at: i64,
    op_id: OperationId,
}

fn write_cursor(operation: &Operation) -> String {
    let cursor = Cursor {
        v: CURSOR_VERSION,
        created_at: operation.created_at,
        op_id: operation.op_id,
    };
    let json = serde_json::to_vec(&cursor).unwrap_or_default();
    base64::encode(&json)
}

fn parse_cursor(text: &str) -> Result<OperationCursor> {
    let bytes = base64::decode(text).ok_or_else(|| invalid("The cursor is invalid"))?;
    let cursor: Cursor =
        serde_json::from_slice(&bytes).map_err(|_| invalid("The cursor is invalid"))?;
    if cursor.v != CURSOR_VERSION {
        return Err(invalid("The cursor belongs to an older format"));
    }
    Ok(OperationCursor {
        created_at: cursor.created_at,
        op_id: cursor.op_id,
    })
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}

fn not_found() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The operation does not exist")
}
