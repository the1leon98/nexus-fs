//! Startup recovery after an unexpected stop (DATABASE.md 10, S5-07).
//!
//! The recovery runs inside [`crate::Core::start`], before the core answers the first request. It
//! never repeats, rolls back or deletes a user file: for every `pending` item it only reads the
//! current state and records what it found.
//!
//! A step is recognised as executed when the state on disk equals its recorded `post_*` values;
//! it counts as not executed when the state equals `pre_*`. Everything else is `failed` with
//! `RECOVERY_UNCLEAR`, so a human can decide. Only NEXUS's own temp files and snapshot copies are
//! removed, and only through their dedicated functions.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use nexus_db::Db;
use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};
use nexus_db::repo::operations::{
    self, ItemCompletion, ItemStatus, Operation, OperationAction, OperationCompletion,
    OperationItem, OperationStatus,
};
use nexus_filesystem::{FsError, Links, NormalizedPath, RootHandle, cleanup_temp, hash_file, stat};
use nexus_protocol::NexusError;
use serde_json::json;

use crate::audit::now_ms;
use crate::error::{blocking, db_error, fs_error};
use crate::ops::{OperationError, SnapshotStore, StepState};

/// Temp files younger than this are left alone; another process could still be writing them.
pub(crate) const TEMP_AGE: Duration = Duration::from_secs(60 * 60);
/// Snapshot files without a database row are removed only after this age (DATABASE.md 10).
pub(crate) const ORPHAN_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// What the startup recovery did. `system.status` reports it so the UI can show a notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecoveryReport {
    /// Operations that were `running` when the process stopped.
    pub operations: u32,
    /// Pending items that were recognised as executed.
    pub items_done: u32,
    /// Pending items that were not executed or could not be classified.
    pub items_failed: u32,
    /// Own temp files that were removed in the affected folders.
    pub temp_files_removed: u64,
    /// Snapshots removed because they expired or exceeded the size limit.
    pub snapshots_purged: u64,
    /// Snapshot rows that lost their file.
    pub snapshots_missing: u64,
    /// Snapshot files that no row referred to and that were removed.
    pub snapshots_orphaned: u64,
    /// Whether `PRAGMA quick_check` reported damage.
    pub database_corrupt: bool,
    /// Whether a valid backup replaced the damaged database.
    pub database_restored: bool,
}

/// Recovers all operations that a crash left `running` and runs the snapshot maintenance.
///
/// # Errors
/// Returns database or file system errors that make a correct classification impossible. The
/// caller must not answer requests when this fails.
pub(crate) async fn recover(
    db: &Db,
    snapshots: &SnapshotStore,
) -> Result<RecoveryReport, NexusError> {
    let mut report = RecoveryReport::default();
    let interrupted = {
        let mut conn = db.read().await.map_err(db_error)?;
        operations::interrupted(&mut conn).await.map_err(db_error)?
    };
    let mut temp_dirs = BTreeSet::new();
    for mut operation in interrupted {
        if operation.status == OperationStatus::Approved {
            // An approved operation crashed before the pipeline marked it running. Continue the
            // Sprint 5 recovery procedure from `running` (S6-05).
            db.write(async |conn| {
                operations::transition(conn, operation.op_id, OperationStatus::Running, now_ms())
                    .await?;
                Ok::<(), nexus_db::DbError>(())
            })
            .await
            .map_err(db_error)?;
            operation.status = OperationStatus::Running;
        }
        recover_operation(db, &operation, &mut report, &mut temp_dirs).await?;
    }

    // Temp files are removed only when no operation is running any more. The core does not accept
    // requests yet, so nothing new can start between this check and the cleanup.
    let still_running = {
        let mut conn = db.read().await.map_err(db_error)?;
        operations::interrupted(&mut conn).await.map_err(db_error)?
    };
    if still_running.is_empty() {
        for dir in temp_dirs {
            report.temp_files_removed = report
                .temp_files_removed
                .saturating_add(cleanup_dir(&dir).await?);
        }
    } else {
        tracing::warn!(
            operations = still_running.len(),
            "temp cleanup skipped because an operation is still running"
        );
    }

    let retention = snapshots.run_retention(db).await.map_err(operation_error)?;
    report.snapshots_purged = retention.purged;
    report.snapshots_missing = retention.missing;
    report.snapshots_orphaned = snapshots
        .cleanup_orphans(db, ORPHAN_AGE)
        .await
        .map_err(operation_error)?;
    Ok(report)
}

/// Records a database recovery (restored copy or a new empty database) in the audit log.
///
/// # Errors
/// Fails if the audit event cannot be stored.
pub(crate) async fn record_database_recovery(
    db: &Db,
    restored_from: Option<&Path>,
    now_ms: i64,
) -> Result<(), NexusError> {
    let target = restored_from.map(|path| path.display().to_string());
    db.write(async |conn| {
        audit::insert(
            conn,
            &NewAuditEvent {
                ts: now_ms,
                principal: "system:recovery".to_owned(),
                event_type: AuditEventType::Recovery,
                op_id: None,
                target,
                details: Some(json!({
                    "database": if restored_from.is_some() { "restored" } else { "replaced" },
                })),
            },
        )
        .await?;
        Ok(())
    })
    .await
    .map_err(db_error)?;
    Ok(())
}

async fn recover_operation(
    db: &Db,
    operation: &Operation,
    report: &mut RecoveryReport,
    temp_dirs: &mut BTreeSet<String>,
) -> Result<(), NexusError> {
    let items = {
        let mut conn = db.read().await.map_err(db_error)?;
        operations::items(&mut conn, operation.op_id)
            .await
            .map_err(db_error)?
    };
    for item in items
        .iter()
        .filter(|item| item.status == ItemStatus::Pending)
    {
        if let Some(dir) = temp_dir(item) {
            temp_dirs.insert(dir);
        }
    }

    for item in items
        .iter()
        .filter(|item| item.status == ItemStatus::Pending)
    {
        let observed = observe(item).await?;
        // A rename or move must also look at the source: the target alone cannot tell a finished
        // move from one that never ran.
        let source = if matches!(item.action, OperationAction::Rename | OperationAction::Move) {
            observe_path(item.src_path.clone(), item.pre_hash.is_some()).await?
        } else {
            None
        };
        let (status, error_code) = classify(item, observed.as_ref(), source.as_ref());
        let item = item.clone();
        db.write(async |conn| {
            operations::finish_item(
                conn,
                item.item_id,
                &ItemCompletion {
                    status,
                    post_hash: item.post_hash.as_deref(),
                    post_size: item.post_size,
                    post_mtime: item.post_mtime,
                    error_code,
                },
            )
            .await
        })
        .await
        .map_err(db_error)?;
    }

    let items = {
        let mut conn = db.read().await.map_err(db_error)?;
        operations::items(&mut conn, operation.op_id)
            .await
            .map_err(db_error)?
    };
    let done = items
        .iter()
        .filter(|item| item.status == ItemStatus::Done)
        .count();
    // Steps are recorded only right before they run, so a step that never started has no row.
    // Older operations without `planned_steps` keep the previous behaviour.
    let planned = match operation.request.get("planned_steps") {
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or(items.len()),
        Some(serde_json::Value::Array(steps)) => steps.len(),
        _ => items.len(),
    };
    let not_started = planned.saturating_sub(items.len());
    let failed = items
        .iter()
        .filter(|item| item.status == ItemStatus::Failed)
        .count()
        + not_started;
    let status = if failed == 0 && done > 0 {
        OperationStatus::Succeeded
    } else if done > 0 {
        OperationStatus::PartiallyFailed
    } else {
        OperationStatus::Failed
    };
    let error_code = if failed == 0 {
        None
    } else {
        items
            .iter()
            .find(|item| item.status == ItemStatus::Failed)
            .and_then(|item| item.error_code.clone())
            .or_else(|| {
                let code = if not_started > 0 {
                    "RECOVERY_NOT_EXECUTED"
                } else {
                    "RECOVERY_UNCLEAR"
                };
                Some(code.to_owned())
            })
    };
    let result = json!({
        "status": format!("{status:?}"),
        "recovered": true,
        "not_started": not_started,
        "items": items.iter().map(|item| json!({
            "seq": item.seq,
            "action": format!("{:?}", item.action),
            "status": format!("{:?}", item.status),
            "error_code": item.error_code,
        })).collect::<Vec<_>>(),
    });
    let done = u32::try_from(done).unwrap_or(u32::MAX);
    let failed = u32::try_from(failed).unwrap_or(u32::MAX);
    let summary = operation.summary.clone();
    let op_id = operation.op_id;
    db.write(async |conn| {
        operations::finish(
            conn,
            op_id,
            &OperationCompletion {
                status,
                result: Some(result),
                error_code: error_code.as_deref(),
            },
            now_ms(),
        )
        .await?;
        audit::insert(
            conn,
            &NewAuditEvent {
                ts: now_ms(),
                principal: "system:recovery".to_owned(),
                event_type: AuditEventType::Recovery,
                op_id: Some(op_id),
                target: Some(summary),
                details: Some(json!({
                    "status": format!("{status:?}"),
                    "items_done": done,
                    "items_failed": failed,
                })),
            },
        )
        .await?;
        Ok(())
    })
    .await
    .map_err(db_error)?;

    report.operations = report.operations.saturating_add(1);
    report.items_done = report.items_done.saturating_add(done);
    report.items_failed = report.items_failed.saturating_add(failed);
    Ok(())
}

/// Classifies one pending item from the state on disk and its stored `pre_*`/`post_*` values.
///
/// `observed` is the target (for a recycle step the source). For a rename or move `source` is the
/// state of the source path, because `pre_*` describes the source, not the target.
fn classify(
    item: &OperationItem,
    observed: Option<&StepState>,
    source: Option<&StepState>,
) -> (ItemStatus, Option<&'static str>) {
    let post_set =
        item.post_hash.is_some() || item.post_size.is_some() || item.post_mtime.is_some();
    if post_set {
        if state_matches(
            observed,
            item.post_hash.as_deref(),
            item.post_size,
            item.post_mtime,
        ) {
            return (ItemStatus::Done, None);
        }
    } else if item.action == OperationAction::Recycle && observed.is_none() {
        // The recycle step succeeds without leaving a target behind.
        return (ItemStatus::Done, None);
    }
    if matches!(item.action, OperationAction::Rename | OperationAction::Move) {
        let pre = |state: Option<&StepState>| {
            state_matches(
                state,
                item.pre_hash.as_deref(),
                item.pre_size,
                item.pre_mtime,
            )
        };
        // The entry keeps its content, size and time when it is renamed or moved.
        if source.is_none() && pre(observed) {
            return (ItemStatus::Done, None);
        }
        if pre(source) && observed.is_none() {
            return (ItemStatus::Failed, Some("RECOVERY_NOT_EXECUTED"));
        }
        return (ItemStatus::Failed, Some("RECOVERY_UNCLEAR"));
    }
    if state_matches(
        observed,
        item.pre_hash.as_deref(),
        item.pre_size,
        item.pre_mtime,
    ) {
        return (ItemStatus::Failed, Some("RECOVERY_NOT_EXECUTED"));
    }
    (ItemStatus::Failed, Some("RECOVERY_UNCLEAR"))
}

/// Whether the observed state equals the stored values.
///
/// No stored value means "the entry did not exist"; it only matches a missing entry.
fn state_matches(
    observed: Option<&StepState>,
    hash: Option<&[u8]>,
    size: Option<i64>,
    mtime: Option<i64>,
) -> bool {
    match observed {
        None => hash.is_none() && size.is_none() && mtime.is_none(),
        Some(state) => {
            (hash.is_none() || state.hash.as_deref() == hash)
                && (size.is_none() || state.size == size)
                && (mtime.is_none() || state.mtime == mtime)
                && (hash.is_some() || size.is_some() || mtime.is_some())
        }
    }
}

async fn observe(item: &OperationItem) -> Result<Option<StepState>, NexusError> {
    let path = match item.action {
        OperationAction::Recycle => item.src_path.clone(),
        _ => item.dst_path.clone().or_else(|| item.src_path.clone()),
    };
    observe_path(path, item.pre_hash.is_some() || item.post_hash.is_some()).await
}

async fn observe_path(
    path: Option<String>,
    with_hash: bool,
) -> Result<Option<StepState>, NexusError> {
    blocking(move || observe_sync(path.as_deref(), with_hash)).await
}

fn observe_sync(path: Option<&str>, with_hash: bool) -> Result<Option<StepState>, NexusError> {
    let Some(path) = path else {
        return Ok(None);
    };
    let normalized = NormalizedPath::parse(path).map_err(|error| fs_error(error.into()))?;
    let (parent, name) = split_parent(&normalized)?;
    let root = match RootHandle::open(&parent) {
        Ok(root) => root,
        Err(FsError::NotFound) => return Ok(None),
        Err(error) => return Err(fs_error(error)),
    };
    let scoped = match root.scope(&name, Links::Deny) {
        Ok(scoped) => scoped,
        Err(FsError::NotFound) => return Ok(None),
        Err(error) => return Err(fs_error(error)),
    };
    let metadata = stat(&scoped).map_err(fs_error)?;
    let hash = if with_hash {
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

fn split_parent(path: &NormalizedPath) -> Result<(NormalizedPath, String), NexusError> {
    let text = path.as_str();
    let Some((parent, name)) = text.rsplit_once('\\') else {
        return Err(NexusError::new(
            nexus_protocol::ErrorCode::PathInvalid,
            "the stored path has no folder",
        ));
    };
    if name.is_empty() {
        return Err(NexusError::new(
            nexus_protocol::ErrorCode::PathInvalid,
            "the stored path has no name",
        ));
    }
    let parent = if parent.len() == 2 && parent.ends_with(':') {
        format!("{parent}\\")
    } else {
        parent.to_owned()
    };
    let parent = NormalizedPath::parse(&parent).map_err(|error| fs_error(error.into()))?;
    Ok((parent, name.to_owned()))
}

/// Folder of a pending item that may hold one of NEXUS's temp files.
fn temp_dir(item: &OperationItem) -> Option<String> {
    let path = match item.action {
        OperationAction::Recycle => item.src_path.as_deref(),
        _ => item.dst_path.as_deref().or(item.src_path.as_deref()),
    }?;
    let (parent, name) = path.rsplit_once('\\')?;
    if name.is_empty() || parent.is_empty() {
        return None;
    }
    if parent.len() == 2 && parent.ends_with(':') {
        Some(format!("{parent}\\"))
    } else {
        Some(parent.to_owned())
    }
}

async fn cleanup_dir(dir: &str) -> Result<u64, NexusError> {
    let dir = dir.to_owned();
    blocking(move || {
        let normalized = NormalizedPath::parse(&dir).map_err(|error| fs_error(error.into()))?;
        let root = match RootHandle::open(&normalized) {
            Ok(root) => root,
            Err(FsError::NotFound) => return Ok(0),
            Err(error) => return Err(fs_error(error)),
        };
        let scoped = root.scope("", Links::Deny).map_err(fs_error)?;
        let removed = cleanup_temp(&scoped, TEMP_AGE).map_err(fs_error)?;
        Ok(u64::try_from(removed).unwrap_or(u64::MAX))
    })
    .await
}

fn operation_error(error: OperationError) -> NexusError {
    crate::files::write::operation_error(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(action: OperationAction) -> OperationItem {
        OperationItem {
            item_id: 1,
            op_id: nexus_protocol::OperationId::new(),
            seq: 0,
            action,
            entry_uid: None,
            src_path: None,
            dst_path: None,
            pre_hash: None,
            post_hash: None,
            pre_size: None,
            post_size: None,
            pre_mtime: None,
            post_mtime: None,
            snapshot_id: None,
            status: ItemStatus::Pending,
            error_code: None,
        }
    }

    #[test]
    fn a_recorded_post_state_is_done() {
        let mut write = item(OperationAction::Write);
        write.post_hash = Some(vec![1]);
        write.post_size = Some(4);
        write.post_mtime = Some(10);
        let observed = StepState {
            hash: Some(vec![1]),
            size: Some(4),
            mtime: Some(10),
            kind: Some(nexus_filesystem::EntryKind::File),
        };
        assert_eq!(
            classify(&write, Some(&observed), None),
            (ItemStatus::Done, None)
        );
    }

    #[test]
    fn the_pre_state_means_not_executed() {
        let mut write = item(OperationAction::Write);
        write.pre_hash = Some(vec![2]);
        write.pre_size = Some(5);
        write.pre_mtime = Some(11);
        let observed = StepState {
            hash: Some(vec![2]),
            size: Some(5),
            mtime: Some(11),
            kind: Some(nexus_filesystem::EntryKind::File),
        };
        assert_eq!(
            classify(&write, Some(&observed), None),
            (ItemStatus::Failed, Some("RECOVERY_NOT_EXECUTED"))
        );
    }

    #[test]
    fn an_unexpected_state_needs_a_human() {
        let mut write = item(OperationAction::Write);
        write.pre_hash = Some(vec![2]);
        write.post_hash = Some(vec![1]);
        let observed = StepState {
            hash: Some(vec![9]),
            size: Some(5),
            mtime: Some(11),
            kind: Some(nexus_filesystem::EntryKind::File),
        };
        assert_eq!(
            classify(&write, Some(&observed), None),
            (ItemStatus::Failed, Some("RECOVERY_UNCLEAR"))
        );
    }

    #[test]
    fn a_recycled_entry_is_done_when_it_is_gone() {
        let recycle = item(OperationAction::Recycle);
        assert_eq!(classify(&recycle, None, None), (ItemStatus::Done, None));
    }

    #[test]
    fn a_move_that_finished_before_its_post_state_was_stored_is_done() {
        // The crash came after the rename but before `record_post`: the source is gone and the
        // target carries the source's old size and time.
        let mut moved = item(OperationAction::Move);
        moved.src_path = Some(r"C:\root\a.txt".to_owned());
        moved.dst_path = Some(r"C:\root\dest\a.txt".to_owned());
        moved.pre_size = Some(5);
        moved.pre_mtime = Some(11);
        let target = StepState {
            hash: None,
            size: Some(5),
            mtime: Some(11),
            kind: Some(nexus_filesystem::EntryKind::File),
        };
        assert_eq!(
            classify(&moved, Some(&target), None),
            (ItemStatus::Done, None)
        );
        // Not executed: the source still has its old state and the target does not exist.
        assert_eq!(
            classify(&moved, None, Some(&target)),
            (ItemStatus::Failed, Some("RECOVERY_NOT_EXECUTED"))
        );
        // Both or neither present: a human decides.
        assert_eq!(
            classify(&moved, Some(&target), Some(&target)),
            (ItemStatus::Failed, Some("RECOVERY_UNCLEAR"))
        );
        assert_eq!(
            classify(&moved, None, None),
            (ItemStatus::Failed, Some("RECOVERY_UNCLEAR"))
        );
    }

    #[test]
    fn a_create_that_never_ran_is_failed_not_done() {
        let create = item(OperationAction::Create);
        assert_eq!(
            classify(&create, None, None),
            (ItemStatus::Failed, Some("RECOVERY_NOT_EXECUTED"))
        );
    }
}
