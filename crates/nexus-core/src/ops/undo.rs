//! `ops.undo`: reverse an earlier operation through the same pipeline (API.md 5, S5-06).
//!
//! Undo creates a **new** operation with `kind = 'undo'` and `undo_of` set. Before any effect it
//! checks the current state against the `post_*` values of the original steps, so an externally
//! changed file is never overwritten. A restore of content takes a snapshot of the current state
//! first and writes the old content atomically (D-108, REC-05).

use nexus_db::repo::operations::{
    self, ItemStatus, OperationAction, OperationItem, OperationKind, OperationStatus,
};
use nexus_db::repo::snapshots::{self, SnapshotState};
use nexus_filesystem::{
    EntryKind, FsError, Links, NormalizedPath, RootHandle, hash_file, snapshot_file_exists, stat,
};
use nexus_protocol::{ErrorCode, NexusError, OperationResultDto, OpsUndoParams};
use serde_json::json;

use crate::context::RequestContext;
use crate::error::{Result, blocking, db_error, fs_error};
use crate::files::write::{self, FileAction, Payload};
use crate::ops::{ExecuteOptions, ExpectedState, OperationPlan, PlannedStep, StepState};
use crate::{Core, roots};

/// `ops.undo`
pub(crate) async fn undo(
    core: &Core,
    context: &RequestContext,
    params: OpsUndoParams,
) -> Result<OperationResultDto> {
    if !context.principal.is_user() {
        return Err(NexusError::new(
            ErrorCode::PermissionDenied,
            "Only the user may undo operations",
        ));
    }
    let (original, items) = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        let original = operations::get(&mut conn, params.op_id)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?;
        let items = operations::items(&mut conn, params.op_id)
            .await
            .map_err(db_error)?;
        (original, items)
    };
    if original.undone_by.is_some() || original.status == OperationStatus::Undone {
        return Err(undo_not_possible("already_undone"));
    }
    if original.status != OperationStatus::Succeeded {
        return Err(undo_not_possible("changed_since"));
    }
    if items
        .iter()
        .any(|item| item.status == ItemStatus::Done && item.action == OperationAction::Recycle)
    {
        return Err(undo_not_possible("restore_from_recycle_bin"));
    }
    let root_id = original
        .root_id
        .ok_or_else(|| undo_not_possible("changed_since"))?;
    let root = roots::find(core, root_id).await?;
    let root_for_path = root.clone();
    let root_path = blocking(move || roots::current_path(&root_for_path)).await?;

    let mut steps = Vec::new();
    let mut payloads = Vec::new();
    for item in items
        .iter()
        .filter(|item| item.status == ItemStatus::Done)
        .rev()
    {
        if item.action == OperationAction::Recycle {
            return Err(undo_not_possible("restore_from_recycle_bin"));
        }
        let current_path = item
            .dst_path
            .as_deref()
            .ok_or_else(|| undo_not_possible("changed_since"))?;
        let current_relative = relative_inside(&root_path, current_path)?;
        let with_hash = item.action == OperationAction::Write;
        // A create or copy that replaced a file has a snapshot of the replaced content. Its undo
        // restores that content; a create or copy without one is simply recycled.
        let restores = item.action == OperationAction::Write
            || (matches!(item.action, OperationAction::Create | OperationAction::Copy)
                && item.snapshot_id.is_some());
        let state = current_state(root_path.clone(), current_relative, with_hash)
            .await?
            .ok_or_else(|| undo_not_possible("changed_since"))?;
        if !state_matches(item, &state, restores) {
            return Err(undo_not_possible("changed_since"));
        }
        let expected = expected_from(item);
        let (step, payload) = match item.action {
            OperationAction::Create | OperationAction::Copy if restores => {
                let (relative, hash) = snapshot_for(core, item).await?;
                let step = PlannedStep::new(OperationAction::Write)
                    .target(current_path)
                    .expect(expected)
                    .with_snapshot();
                (
                    step,
                    Payload::Snapshot {
                        base: core.snapshots.base().clone(),
                        relative,
                        hash,
                    },
                )
            }
            OperationAction::Mkdir | OperationAction::Create | OperationAction::Copy => {
                let step = PlannedStep::new(OperationAction::Recycle)
                    .source(current_path)
                    .expect(expected);
                (step, Payload::None)
            }
            OperationAction::Rename | OperationAction::Move => {
                let target = item
                    .src_path
                    .as_deref()
                    .ok_or_else(|| undo_not_possible("changed_since"))?;
                let target_relative = relative_inside(&root_path, target)?;
                if current_state(root_path.clone(), target_relative, false)
                    .await?
                    .is_some()
                {
                    return Err(undo_not_possible("target_exists"));
                }
                let action = if item.action == OperationAction::Rename {
                    OperationAction::Rename
                } else {
                    OperationAction::Move
                };
                let step = PlannedStep::new(action)
                    .source(current_path)
                    .target(target)
                    .expect(expected);
                (step, Payload::None)
            }
            OperationAction::Write => {
                let (relative, hash) = snapshot_for(core, item).await?;
                let step = PlannedStep::new(OperationAction::Write)
                    .target(current_path)
                    .expect(expected)
                    .with_snapshot();
                (
                    step,
                    Payload::Snapshot {
                        base: core.snapshots.base().clone(),
                        relative,
                        hash,
                    },
                )
            }
            OperationAction::Recycle => unreachable!("checked above"),
        };
        steps.push(step);
        payloads.push(payload);
        if item.action == OperationAction::Move && item.snapshot_id.is_some() {
            // Moving over a file replaced it; restore that file after the move went back.
            let (relative, hash) = snapshot_for(core, item).await?;
            steps.push(PlannedStep::new(OperationAction::Create).target(current_path));
            payloads.push(Payload::Snapshot {
                base: core.snapshots.base().clone(),
                relative,
                hash,
            });
        }
    }
    if steps.is_empty() {
        return Err(undo_not_possible("changed_since"));
    }

    let mut plan = OperationPlan::new(
        OperationKind::Undo,
        format!("Undo {}", original.summary),
        json!({ "undo_of": original.op_id.to_string() }),
    )
    .root(root_id)
    .undo_of(original.op_id);
    for step in steps {
        plan = plan.step(step);
    }
    let action = FileAction::new(root_path, payloads, core.snapshots.clone(), true);

    if params.dry_run {
        let result = core
            .operations
            .preview(&core.db, context, &plan)
            .await
            .map_err(write::operation_error)?;
        return Ok(write::result_dto(result));
    }
    let result = core
        .operations
        .execute(&core.db, context, &plan, &action, &ExecuteOptions::new())
        .await
        .map_err(write::operation_error)?;
    if result.status != OperationStatus::Succeeded {
        return Err(undo_failure(&result));
    }
    let finish = {
        let op_id = original.op_id;
        let undo_id = result.op_id;
        core.db
            .write(async |conn| {
                operations::transition(
                    conn,
                    op_id,
                    OperationStatus::Undone,
                    crate::audit::now_ms(),
                )
                .await?;
                operations::set_undone_by(conn, op_id, undo_id).await?;
                Ok(())
            })
            .await
    };
    finish.map_err(db_error)?;
    write::update_index(core, &root, &plan, &result).await;
    Ok(write::result_dto(result))
}

/// Whether a step of the original operation still matches its `post_*` values.
fn state_matches(item: &OperationItem, state: &StepState, restores: bool) -> bool {
    if item.action == OperationAction::Write {
        return item
            .post_hash
            .as_ref()
            .is_some_and(|hash| state.hash.as_ref() == Some(hash));
    }
    if restores {
        // A replaced file has no post hash; size, time and kind still identify the new content.
        return item.post_size.is_none_or(|size| state.size == Some(size))
            && item
                .post_mtime
                .is_none_or(|mtime| state.mtime == Some(mtime))
            && match item.action {
                OperationAction::Create => state.kind == Some(EntryKind::File),
                _ => true,
            };
    }
    item.post_size.is_none_or(|size| state.size == Some(size))
        && item
            .post_mtime
            .is_none_or(|mtime| state.mtime == Some(mtime))
        && match item.action {
            OperationAction::Mkdir => state.kind == Some(EntryKind::Dir),
            OperationAction::Create => state.kind == Some(EntryKind::File),
            _ => true,
        }
}

fn expected_from(item: &OperationItem) -> ExpectedState {
    ExpectedState {
        hash: if item.action == OperationAction::Write {
            item.post_hash.clone()
        } else {
            None
        },
        size: item.post_size,
        mtime: item.post_mtime,
        kind: match item.action {
            OperationAction::Mkdir => Some(EntryKind::Dir),
            OperationAction::Create | OperationAction::Write => Some(EntryKind::File),
            _ => None,
        },
    }
}

async fn snapshot_for(core: &Core, item: &OperationItem) -> Result<(String, Vec<u8>)> {
    let snapshot_id = item
        .snapshot_id
        .as_deref()
        .ok_or_else(|| undo_not_possible("snapshot_missing"))?;
    let snapshot = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        snapshots::get(&mut conn, snapshot_id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| undo_not_possible("snapshot_missing"))?
    };
    if snapshot.state != SnapshotState::Available {
        return Err(undo_not_possible("snapshot_missing"));
    }
    let base = core.snapshots.base().clone();
    let relative = snapshot.store_rel_path.clone();
    let exists = blocking(move || snapshot_file_exists(&base, &relative).map_err(fs_error)).await?;
    if !exists {
        let id = snapshot.snapshot_id.clone();
        core.db
            .write(async |conn| snapshots::set_state(conn, &id, SnapshotState::Missing).await)
            .await
            .map_err(db_error)?;
        return Err(undo_not_possible("snapshot_missing"));
    }
    Ok((snapshot.store_rel_path, snapshot.hash))
}

async fn current_state(
    root_path: NormalizedPath,
    relative: String,
    with_hash: bool,
) -> Result<Option<StepState>> {
    blocking(move || {
        let root = RootHandle::open(&root_path).map_err(fs_error)?;
        match root.scope(&relative, Links::Deny) {
            Ok(scoped) => {
                let metadata = stat(&scoped).map_err(fs_error)?;
                let hash = if with_hash && metadata.kind == EntryKind::File {
                    Some(hash_file(&scoped).map_err(fs_error)?.as_bytes().to_vec())
                } else {
                    None
                };
                Ok(Some(StepState {
                    hash,
                    size: metadata.size.and_then(|size| i64::try_from(size).ok()),
                    mtime: Some(metadata.modified_at),
                    kind: Some(metadata.kind),
                }))
            }
            Err(FsError::NotFound) => Ok(None),
            Err(error) => Err(fs_error(error)),
        }
    })
    .await
}

fn relative_inside(root_path: &NormalizedPath, absolute: &str) -> Result<String> {
    let absolute = NormalizedPath::parse(absolute).map_err(|error| fs_error(error.into()))?;
    absolute
        .relative_to(root_path)
        .filter(|relative| !relative.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| undo_not_possible("changed_since"))
}

fn undo_failure(result: &crate::ops::OperationResult) -> NexusError {
    let code = result
        .items
        .iter()
        .find(|item| item.status == ItemStatus::Failed)
        .and_then(|item| item.error_code.as_deref())
        .unwrap_or("INTERNAL");
    match code {
        "CONFLICT" => undo_not_possible("changed_since"),
        "ALREADY_EXISTS" => undo_not_possible("target_exists"),
        _ => write::code_error(code, "The undo operation failed"),
    }
}

fn undo_not_possible(reason: &str) -> NexusError {
    NexusError::new(
        ErrorCode::UndoNotPossible,
        "The operation cannot be undone in its current state",
    )
    .with_details(json!({ "reason": reason }))
}

fn not_found() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The operation does not exist")
}
