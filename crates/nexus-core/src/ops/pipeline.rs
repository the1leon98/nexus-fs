//! The write-ahead pipeline of changing operations (ARCHITECTURE.md 5, SECURITY.md 6).
//!
//! Every write goes through the same order:
//!
//! 1. Check the caller and the plan.
//! 2. Lock every path in a fixed order.
//! 3. Read the current state and compare it with what the plan expects.
//! 4. Store the step with `status = 'pending'` and its `pre_*` values.
//! 5. Run the file system action.
//! 6. Store `done` and the `post_*` values, or `failed` with an error code.
//!
//! A crash after step 4 leaves a pending row that the recovery in S5-07 can find.

use std::future::Future;
use std::pin::Pin;

use nexus_db::Db;
use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};
use nexus_db::repo::operations::{
    self, ItemCompletion, ItemStatus, NewOperation, NewOperationItem, OperationAction,
    OperationCompletion, OperationStatus,
};
use nexus_filesystem::{EntryKind, FsError};
use nexus_protocol::{NexusError, OperationId};
use serde_json::json;

use crate::audit::now_ms;
use crate::context::RequestContext;

use super::locks::{LOCK_TIMEOUT, LockError, PathLocks};
use super::plan::{OperationPlan, PlannedStep};

/// More steps than this are rejected before anything happens (SECURITY.md 5).
pub const MAX_STEPS: usize = 1000;

/// How many independent operations may run at the same time (ARCHITECTURE.md 5).
pub const MAX_PARALLEL: usize = 4;

/// A future returned by [`StepAction`].
pub type StepFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, OperationError>> + Send + 'a>>;

/// State of a step before or after its action, matching the `pre_*` and `post_*` columns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepState {
    /// BLAKE3 hash of the content.
    pub hash: Option<Vec<u8>>,
    /// Size in bytes.
    pub size: Option<i64>,
    /// Modification time in Unix milliseconds.
    pub mtime: Option<i64>,
    /// Kind of the entry.
    pub kind: Option<EntryKind>,
}

/// Everything a [`StepAction`] may use while it runs.
#[derive(Debug, Clone, Copy)]
pub struct StepCall<'a> {
    /// Database that holds the pending item. Test actions read it to prove the write-ahead rule.
    pub db: &'a Db,
    /// The operation.
    pub op_id: OperationId,
    /// Position of the step, starting at 0.
    pub seq: i64,
    /// The planned step.
    pub step: &'a PlannedStep,
    /// Stop inside `write_atomic` instead of renaming the temp file (S5-07, REC-03).
    #[cfg(any(test, feature = "fault-injection"))]
    pub write_crash: bool,
}

/// Everything a [`StepAction`] may use while it takes a snapshot.
#[derive(Debug, Clone, Copy)]
pub struct SnapshotCall<'a> {
    /// Database that receives the snapshot row.
    pub db: &'a Db,
    /// The operation.
    pub op_id: OperationId,
    /// Position of the step, starting at 0.
    pub seq: i64,
    /// The planned step.
    pub step: &'a PlannedStep,
}

/// Content that an operation keeps in memory for one step (S6-05).
#[derive(Debug, Clone, Default)]
pub enum StepPayload {
    /// The step needs no content.
    #[default]
    None,
    /// New bytes for a create or write step; staged outside the database while approval waits.
    Bytes(Vec<u8>),
    /// Restore the content of an existing snapshot.
    Snapshot {
        /// Path relative to the snapshot base folder.
        relative: String,
        /// Hash the restored content must have.
        hash: Vec<u8>,
    },
}

/// What the pipeline can do with a step.
///
/// S5-04 implements it with the functions of `nexus-filesystem`; tests use a fake action.
pub trait StepAction: Send + Sync {
    /// Reads the current state without changing anything (step 3 of the pipeline).
    fn pre<'a>(&'a self, step: &'a PlannedStep) -> StepFuture<'a, StepState>;

    /// Reads the current state for an approval request, including the hash of existing files.
    fn pre_for_approval<'a>(&'a self, step: &'a PlannedStep) -> StepFuture<'a, StepState> {
        self.pre(step)
    }

    /// Reads the current state of the step's stored path, or `None` when it does not exist.
    ///
    /// Approval execution compares this state with the stored `pre_*` values before any effect.
    fn observe<'a>(&'a self, _step: &'a PlannedStep) -> StepFuture<'a, Option<StepState>> {
        Box::pin(async { Ok(None) })
    }

    /// Returns the payload of one step so an approval request can stage it.
    fn payload(&self, _seq: i64) -> StepPayload {
        StepPayload::None
    }

    /// Takes a snapshot of the target before the item is stored (S5-05).
    ///
    /// Returns the snapshot identifier, or `None` when the step needs no snapshot. A failure stops
    /// the operation before the file system action runs.
    fn snapshot<'a>(&'a self, _call: SnapshotCall<'a>) -> StepFuture<'a, Option<String>> {
        Box::pin(async { Ok(None) })
    }

    /// Changes the file system (step 5). The pending item is already committed when this runs.
    fn execute<'a>(&'a self, call: StepCall<'a>) -> StepFuture<'a, StepState>;
}

/// Why the pipeline could not finish a plan.
#[derive(Debug, thiserror::Error)]
pub enum OperationError {
    /// Another operation held one of the paths for longer than [`LOCK_TIMEOUT`] (`BUSY`).
    #[error("another operation is using this path")]
    Busy,
    /// The plan has more than [`MAX_STEPS`] steps (`TOO_LARGE`).
    #[error("the operation has more than {MAX_STEPS} steps")]
    TooLarge,
    /// The caller may not change files (`PERMISSION_DENIED`).
    #[error("the caller may not change files")]
    PermissionDenied,
    /// The state on disk differs from what the plan expected (`CONFLICT`).
    #[error("the file changed since it was checked")]
    Conflict,
    /// A test or the fault injection of S5-07 stopped the pipeline.
    #[error("the operation was stopped by fault injection")]
    Injected,
    /// An action reported a stable error code.
    #[error("{message}")]
    Action {
        /// Stable code stored in `operation_items.error_code`.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// The file system rejected a step.
    #[error(transparent)]
    Storage(#[from] FsError),
    /// The database rejected a step.
    #[error(transparent)]
    Database(#[from] nexus_db::DbError),
    /// A protocol error was reported by the action.
    #[error(transparent)]
    Protocol(#[from] NexusError),
}

impl OperationError {
    /// Creates an action failure with a stable code.
    #[must_use]
    pub fn action(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Action {
            code: code.into(),
            message: message.into(),
        }
    }

    /// The stable code stored in `operations.error_code` and `operation_items.error_code`.
    #[must_use]
    pub fn code(&self) -> String {
        match self {
            Self::Busy => "BUSY",
            Self::TooLarge => "TOO_LARGE",
            Self::PermissionDenied => "PERMISSION_DENIED",
            Self::Conflict => "CONFLICT",
            Self::Injected => "INJECTED",
            Self::Action { code, .. } => code,
            Self::Storage(error) => storage_code(error),
            Self::Database(_) => "INTERNAL",
            Self::Protocol(error) => protocol_code(error),
        }
        .to_owned()
    }
}

impl From<LockError> for OperationError {
    fn from(_: LockError) -> Self {
        Self::Busy
    }
}

fn storage_code(error: &FsError) -> &'static str {
    match error {
        FsError::NotFound => "NOT_FOUND",
        FsError::Locked => "LOCKED",
        FsError::AccessDenied => "IO_ERROR",
        FsError::ReparsePointDenied | FsError::LinkLoop => "REPARSE_POINT_DENIED",
        FsError::AlreadyExists => "ALREADY_EXISTS",
        FsError::CrossVolume => "CROSS_VOLUME",
        FsError::DiskFull => "DISK_FULL",
        FsError::NoRecycleBin => "NOT_SUPPORTED",
        FsError::TooLarge => "TOO_LARGE",
        FsError::Injected => "INJECTED",
        FsError::NotAChild
        | FsError::NotADirectory
        | FsError::NotAFile
        | FsError::NameNotUnicode => "IO_ERROR",
        FsError::Path(_) | FsError::NotAllowed | FsError::Io(_) => "IO_ERROR",
    }
}

fn protocol_code(error: &NexusError) -> &'static str {
    use nexus_protocol::ErrorCode;
    match error.code {
        ErrorCode::AlreadyExists => "ALREADY_EXISTS",
        ErrorCode::Conflict => "CONFLICT",
        ErrorCode::NotFound => "NOT_FOUND",
        ErrorCode::Locked => "LOCKED",
        ErrorCode::PathInvalid | ErrorCode::PathOutsideRoot | ErrorCode::ReparsePointDenied => {
            "PATH_INVALID"
        }
        ErrorCode::PermissionDenied => "PERMISSION_DENIED",
        ErrorCode::TooLarge => "TOO_LARGE",
        _ => "INTERNAL",
    }
}

/// One step as the caller sees it after the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultItem {
    /// Position, starting at 0.
    pub seq: i64,
    /// What the step does.
    pub action: OperationAction,
    /// Final status.
    pub status: ItemStatus,
    /// Stable error code of a failed step.
    pub error_code: Option<String>,
}

/// Result of a preview or an executed operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationResult {
    /// The recorded operation.
    pub op_id: OperationId,
    /// Status of the operation.
    pub status: OperationStatus,
    /// Human-readable summary.
    pub summary: String,
    /// Every step, in order.
    pub items: Vec<ResultItem>,
    /// Approval that waits for a decision, when the operation is `pending_approval`.
    pub approval_id: Option<String>,
    /// Agent dry runs only: whether executing this request would need approval.
    pub approval_required: Option<bool>,
    /// Stable error code of a failed operation.
    pub error_code: Option<String>,
}

/// Extra behaviour for tests and for the crash simulation of S5-07.
#[derive(Debug, Clone, Default)]
pub struct ExecuteOptions {
    /// Stop after this step without finishing the operation, as a crash would.
    #[cfg(any(test, feature = "fault-injection"))]
    #[doc(hidden)]
    pub abort_after: Option<i64>,
    /// Stop after the `pending` commit and before the file system action (REC-01).
    #[cfg(any(test, feature = "fault-injection"))]
    #[doc(hidden)]
    pub abort_after_pending: Option<i64>,
    /// Stop after the file system action and its recorded `post_*`, before `done` (REC-02).
    #[cfg(any(test, feature = "fault-injection"))]
    #[doc(hidden)]
    pub abort_before_done: Option<i64>,
    /// Stop inside `write_atomic` after the temp file was written (REC-03).
    #[cfg(any(test, feature = "fault-injection"))]
    #[doc(hidden)]
    pub write_crash: bool,
}

impl ExecuteOptions {
    /// Creates the normal options.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Running operations and their shared path locks.
#[derive(Debug)]
pub struct Operations {
    locks: PathLocks,
    parallel: tokio::sync::Semaphore,
}

impl Operations {
    /// Creates the pipeline state for one core.
    #[must_use]
    pub fn new() -> Self {
        Self {
            locks: PathLocks::new(),
            parallel: tokio::sync::Semaphore::new(MAX_PARALLEL),
        }
    }

    /// Returns the path locks, for tests and for S5-07.
    #[must_use]
    pub fn locks(&self) -> &PathLocks {
        &self.locks
    }

    /// Checks and plans without changing anything, and stores the operation as `previewed`.
    ///
    /// # Errors
    /// Returns [`OperationError::TooLarge`] before any database write, and database errors.
    pub async fn preview(
        &self,
        db: &Db,
        context: &RequestContext,
        plan: &OperationPlan,
    ) -> Result<OperationResult, OperationError> {
        if !context.principal.is_user() {
            return Err(OperationError::PermissionDenied);
        }
        self.preview_inner(db, context, plan, None).await
    }

    /// Preview after the caller's permissions were already checked by the handler (S6-05).
    ///
    /// # Errors
    /// Returns [`OperationError::TooLarge`] before any database write, and database errors.
    pub(crate) async fn preview_authorized(
        &self,
        db: &Db,
        context: &RequestContext,
        plan: &OperationPlan,
        approval_required: Option<bool>,
    ) -> Result<OperationResult, OperationError> {
        self.preview_inner(db, context, plan, approval_required)
            .await
    }

    async fn preview_inner(
        &self,
        db: &Db,
        context: &RequestContext,
        plan: &OperationPlan,
        approval_required: Option<bool>,
    ) -> Result<OperationResult, OperationError> {
        if plan.steps.len() > MAX_STEPS {
            return Err(OperationError::TooLarge);
        }
        let op_id = OperationId::new();
        db.write(async |conn| {
            operations::create(
                conn,
                &NewOperation {
                    op_id,
                    kind: plan.kind,
                    status: OperationStatus::Previewed,
                    principal: context.principal.to_string(),
                    session_id: context.session_id.to_string(),
                    root_id: plan.root_id,
                    summary: plan.summary.clone(),
                    request: plan.request.clone(),
                    created_at: now_ms(),
                    undo_of: plan.undo_of,
                },
            )
            .await
        })
        .await?;
        Ok(OperationResult {
            op_id,
            status: OperationStatus::Previewed,
            summary: plan.summary.clone(),
            items: plan
                .steps
                .iter()
                .enumerate()
                .map(|(index, step)| ResultItem {
                    seq: i64::try_from(index).unwrap_or(i64::MAX),
                    action: step.action,
                    status: ItemStatus::Pending,
                    error_code: None,
                })
                .collect(),
            approval_id: None,
            approval_required,
            error_code: None,
        })
    }

    /// Runs the plan through the write-ahead pipeline.
    ///
    /// # Errors
    /// Returns an error before any effect for a denied caller, too many steps, or a lock timeout.
    /// Errors after the operation started are stored in the operation and its items.
    pub async fn execute(
        &self,
        db: &Db,
        context: &RequestContext,
        plan: &OperationPlan,
        action: &dyn StepAction,
        options: &ExecuteOptions,
    ) -> Result<OperationResult, OperationError> {
        if !context.principal.is_user() {
            return Err(OperationError::PermissionDenied);
        }
        self.execute_inner(db, context, plan, action, options).await
    }

    /// Runs the plan for an agent after the handler checked its permission (S6-05).
    ///
    /// # Errors
    /// Same as [`Operations::execute`].
    pub(crate) async fn execute_authorized(
        &self,
        db: &Db,
        context: &RequestContext,
        plan: &OperationPlan,
        action: &dyn StepAction,
        options: &ExecuteOptions,
    ) -> Result<OperationResult, OperationError> {
        self.execute_inner(db, context, plan, action, options).await
    }

    async fn execute_inner(
        &self,
        db: &Db,
        context: &RequestContext,
        plan: &OperationPlan,
        action: &dyn StepAction,
        options: &ExecuteOptions,
    ) -> Result<OperationResult, OperationError> {
        #[cfg(not(any(test, feature = "fault-injection")))]
        let _ = options;
        if plan.steps.len() > MAX_STEPS {
            return Err(OperationError::TooLarge);
        }

        // Keep only a fixed number of independent operations in flight. A full queue is a busy
        // server, not a reason to change anything.
        let _slot = match tokio::time::timeout(LOCK_TIMEOUT, self.parallel.acquire()).await {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return Err(OperationError::Busy),
            Err(_) => return Err(OperationError::Busy),
        };
        let _locks = self.locks.acquire(&plan.lock_keys(), LOCK_TIMEOUT).await?;

        let op_id = OperationId::new();
        // Write-ahead: the operation row is stored before any file changes.
        tracing::Instrument::instrument(
            async {
                db.write(async |conn| {
                    operations::create(
                        conn,
                        &NewOperation {
                            op_id,
                            kind: plan.kind,
                            status: OperationStatus::Running,
                            principal: context.principal.to_string(),
                            session_id: context.session_id.to_string(),
                            root_id: plan.root_id,
                            summary: plan.summary.clone(),
                            request: stored_request(plan),
                            created_at: now_ms(),
                            undo_of: plan.undo_of,
                        },
                    )
                    .await
                })
                .await?;
                Ok::<(), OperationError>(())
            },
            tracing::info_span!("ops.write_ahead"),
        )
        .await?;

        let mut items = Vec::with_capacity(plan.steps.len());
        let mut failure: Option<OperationError> = None;
        let mut any_done = false;
        let mut next_index = 0;
        for (index, step) in plan.steps.iter().enumerate() {
            let seq = i64::try_from(index).unwrap_or(i64::MAX);
            next_index = index + 1;

            let checked = action.pre(step).await;
            let (pre, mut step_error) = match checked {
                Ok(state) => (state, None),
                Err(error) => (StepState::default(), Some(error)),
            };
            if step_error.is_none()
                && let Some(expected) = &step.expected
                && !expected_matches(expected, &pre)
            {
                step_error = Some(OperationError::Conflict);
            }

            // The snapshot is taken before the pending item is committed, so a failure leaves the
            // file unchanged and no item claims to have started the change (S5-05).
            let mut snapshot_id = None;
            if step_error.is_none() && step.snapshot {
                match take_snapshot(action, db, op_id, seq, step).await {
                    Ok(id) => snapshot_id = id,
                    Err(error) => step_error = Some(error),
                }
            }

            let pre_values = (step_error.is_none()).then_some(&pre);
            let item_id = db
                .write(async |conn| {
                    operations::add_item(
                        conn,
                        &NewOperationItem {
                            op_id,
                            seq,
                            action: step.action,
                            entry_uid: step.entry_uid,
                            src_path: step.src_path.as_deref(),
                            dst_path: step.dst_path.as_deref(),
                            pre_hash: pre_values.and_then(|value| value.hash.as_deref()),
                            pre_size: pre_values.and_then(|value| value.size),
                            pre_mtime: pre_values.and_then(|value| value.mtime),
                            snapshot_id: snapshot_id.as_deref(),
                        },
                    )
                    .await
                })
                .await?;

            if let Some(error) = step_error {
                finish_step(db, item_id, ItemStatus::Failed, None, Some(&error.code())).await?;
                items.push(result_item(
                    seq,
                    step,
                    ItemStatus::Failed,
                    Some(error.code()),
                ));
                failure = Some(error);
                break;
            }

            #[cfg(any(test, feature = "fault-injection"))]
            if options.abort_after_pending == Some(seq) {
                // A crash leaves the item pending and the file unchanged (REC-01).
                return Err(OperationError::Injected);
            }

            match tracing::Instrument::instrument(
                action.execute(StepCall {
                    db,
                    op_id,
                    seq,
                    step,
                    #[cfg(any(test, feature = "fault-injection"))]
                    write_crash: options.write_crash,
                }),
                tracing::info_span!("ops.fs"),
            )
            .await
            {
                Ok(post) => {
                    // The observed state is stored while the item is still pending, so a crash
                    // before `done` can be recognised as executed (REC-02, DATABASE.md 10).
                    db.write(async |conn| {
                        operations::record_post(
                            conn,
                            item_id,
                            post.hash.as_deref(),
                            post.size,
                            post.mtime,
                        )
                        .await
                    })
                    .await?;
                    #[cfg(any(test, feature = "fault-injection"))]
                    if options.abort_before_done == Some(seq) {
                        return Err(OperationError::Injected);
                    }
                    finish_step(db, item_id, ItemStatus::Done, Some(&post), None).await?;
                    items.push(result_item(seq, step, ItemStatus::Done, None));
                    any_done = true;
                    #[cfg(any(test, feature = "fault-injection"))]
                    if options.abort_after == Some(seq) {
                        // A crash leaves the operation running and later steps unrecorded.
                        return Err(OperationError::Injected);
                    }
                }
                Err(error) => {
                    if matches!(error, OperationError::Injected) {
                        // The injected abort happens inside the action; the item stays pending.
                        return Err(error);
                    }
                    finish_step(db, item_id, ItemStatus::Failed, None, Some(&error.code())).await?;
                    items.push(result_item(
                        seq,
                        step,
                        ItemStatus::Failed,
                        Some(error.code()),
                    ));
                    failure = Some(error);
                    break;
                }
            }
        }

        // The remaining steps were never started. Record them as skipped, not as pending, so that
        // recovery does not think they were interrupted.
        if next_index < plan.steps.len() {
            for (index, step) in plan.steps.iter().enumerate().skip(next_index) {
                let seq = i64::try_from(index).unwrap_or(i64::MAX);
                let item_id = db
                    .write(async |conn| {
                        operations::add_item(
                            conn,
                            &NewOperationItem {
                                op_id,
                                seq,
                                action: step.action,
                                entry_uid: step.entry_uid,
                                src_path: step.src_path.as_deref(),
                                dst_path: step.dst_path.as_deref(),
                                pre_hash: None,
                                pre_size: None,
                                pre_mtime: None,
                                snapshot_id: None,
                            },
                        )
                        .await
                    })
                    .await?;
                finish_step(db, item_id, ItemStatus::Skipped, None, None).await?;
                items.push(result_item(seq, step, ItemStatus::Skipped, None));
            }
        }

        let status = if failure.is_some() {
            if any_done {
                OperationStatus::PartiallyFailed
            } else {
                OperationStatus::Failed
            }
        } else {
            OperationStatus::Succeeded
        };
        let error_code = failure.as_ref().map(OperationError::code);
        let result = OperationResult {
            op_id,
            status,
            summary: plan.summary.clone(),
            items,
            approval_id: None,
            approval_required: None,
            error_code: error_code.clone(),
        };
        let stored = json!({
            "status": format!("{status:?}"),
            "items": result.items.iter().map(|item| json!({
                "seq": item.seq,
                "action": format!("{:?}", item.action),
                "status": format!("{:?}", item.status),
                "error_code": item.error_code,
            })).collect::<Vec<_>>(),
        });
        // Finish row and audit event share one transaction; this is the audit phase of a call.
        tracing::Instrument::instrument(
            db.write(async |conn| {
                operations::finish(
                    conn,
                    op_id,
                    &OperationCompletion {
                        status,
                        result: Some(stored),
                        error_code: error_code.as_deref(),
                    },
                    now_ms(),
                )
                .await?;
                let event_type = if status == OperationStatus::Succeeded {
                    AuditEventType::OpExecuted
                } else {
                    AuditEventType::OpFailed
                };
                audit::insert(
                    conn,
                    &NewAuditEvent {
                        ts: now_ms(),
                        principal: context.principal.to_string(),
                        event_type,
                        op_id: Some(op_id),
                        target: Some(plan.summary.clone()),
                        details: Some(json!({
                            "kind": format!("{:?}", plan.kind),
                            "status": format!("{status:?}"),
                            "error_code": error_code,
                        })),
                    },
                )
                .await?;
                Ok(())
            }),
            tracing::info_span!("ops.audit"),
        )
        .await?;
        Ok(result)
    }

    /// Executes an operation that a human approved (S6-05).
    ///
    /// The operation and its `pending` items were stored with their `pre_*` values when the agent
    /// asked. Under the path locks the current state is compared with those values; a deviation
    /// finishes the operation as `failed` with `CONFLICT` without touching a file. Otherwise the
    /// normal write-ahead procedure runs: snapshot, action, post values, done.
    ///
    /// # Errors
    /// Returns lock, database or injected abort errors. A detected state change is not an error
    /// here; it is stored as a failed operation and returned in the result.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn execute_approved(
        &self,
        db: &Db,
        audit_context: &RequestContext,
        op_id: OperationId,
        plan: &OperationPlan,
        action: &dyn StepAction,
        stored_pre_kinds: &[Option<EntryKind>],
        options: &ExecuteOptions,
        now: i64,
    ) -> Result<OperationResult, OperationError> {
        #[cfg(not(any(test, feature = "fault-injection")))]
        let _ = options;
        if plan.steps.len() > MAX_STEPS {
            return Err(OperationError::TooLarge);
        }
        let items = {
            let mut conn = db.read().await?;
            operations::items(&mut conn, op_id).await?
        };
        if items.len() != plan.steps.len() || stored_pre_kinds.len() != plan.steps.len() {
            return Err(OperationError::action(
                "INTERNAL",
                "the stored approval plan does not match its steps",
            ));
        }

        let _slot = match tokio::time::timeout(LOCK_TIMEOUT, self.parallel.acquire()).await {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return Err(OperationError::Busy),
            Err(_) => return Err(OperationError::Busy),
        };
        let _locks = self.locks.acquire(&plan.lock_keys(), LOCK_TIMEOUT).await?;

        db.write(async |conn| {
            operations::transition(conn, op_id, OperationStatus::Running, now).await?;
            Ok::<(), nexus_db::DbError>(())
        })
        .await?;

        // Re-check the state against the stored pre_* values before any snapshot or action.
        let mut conflict: Option<(usize, OperationError)> = None;
        for (index, step) in plan.steps.iter().enumerate() {
            let item = &items[index];
            let stored_missing = item.pre_hash.is_none()
                && item.pre_size.is_none()
                && item.pre_mtime.is_none()
                && stored_pre_kinds[index].is_none();
            let observed = match action.observe(step).await {
                Ok(observed) => observed,
                Err(error) => {
                    conflict = Some((index, error));
                    break;
                }
            };
            let matches = match observed {
                None => stored_missing,
                Some(state) => {
                    !stored_missing
                        && stored_pre_kinds[index].is_none_or(|kind| state.kind == Some(kind))
                        && item
                            .pre_hash
                            .as_ref()
                            .is_none_or(|hash| state.hash.as_ref() == Some(hash))
                }
            };
            if !matches {
                conflict = Some((index, OperationError::Conflict));
                break;
            }
        }

        if let Some((conflict_index, _error)) = conflict {
            let mut result_items = Vec::with_capacity(plan.steps.len());
            for (index, step) in plan.steps.iter().enumerate() {
                let item = &items[index];
                let (status, code) = if index == conflict_index {
                    (ItemStatus::Failed, Some("CONFLICT"))
                } else {
                    (ItemStatus::Skipped, None)
                };
                db.write(async |conn| {
                    operations::finish_item(
                        conn,
                        item.item_id,
                        &ItemCompletion {
                            status,
                            post_hash: None,
                            post_size: None,
                            post_mtime: None,
                            error_code: code,
                        },
                    )
                    .await?;
                    Ok::<(), nexus_db::DbError>(())
                })
                .await?;
                result_items.push(ResultItem {
                    seq: item.seq,
                    action: step.action,
                    status,
                    error_code: code.map(str::to_owned),
                });
            }
            let result = OperationResult {
                op_id,
                status: OperationStatus::Failed,
                summary: plan.summary.clone(),
                items: result_items,
                approval_id: None,
                approval_required: None,
                error_code: Some("CONFLICT".to_owned()),
            };
            finish_operation_and_audit(db, audit_context, op_id, plan, &result, now).await?;
            return Ok(result);
        }

        let mut result_items = Vec::with_capacity(plan.steps.len());
        let mut failure: Option<OperationError> = None;
        let mut any_done = false;
        let mut next_index = 0;
        for (index, step) in plan.steps.iter().enumerate() {
            let item = &items[index];
            next_index = index + 1;
            let seq = item.seq;

            let mut step_error: Option<OperationError> = None;
            let mut snapshot_id: Option<String> = None;
            if step.snapshot {
                match take_snapshot(action, db, op_id, seq, step).await {
                    Ok(id) => snapshot_id = id,
                    Err(error) => step_error = Some(error),
                }
            }
            if snapshot_id.is_some() {
                let id = snapshot_id.clone();
                db.write(async |conn| {
                    operations::set_snapshot(conn, item.item_id, id.as_deref()).await?;
                    Ok::<(), nexus_db::DbError>(())
                })
                .await?;
            }

            if let Some(error) = step_error {
                finish_step(
                    db,
                    item.item_id,
                    ItemStatus::Failed,
                    None,
                    Some(&error.code()),
                )
                .await?;
                result_items.push(result_item(
                    seq,
                    step,
                    ItemStatus::Failed,
                    Some(error.code()),
                ));
                failure = Some(error);
                break;
            }

            #[cfg(any(test, feature = "fault-injection"))]
            if options.abort_after_pending == Some(seq) {
                // A crash leaves the item pending and the file unchanged (REC-01).
                return Err(OperationError::Injected);
            }

            match tracing::Instrument::instrument(
                action.execute(StepCall {
                    db,
                    op_id,
                    seq,
                    step,
                    #[cfg(any(test, feature = "fault-injection"))]
                    write_crash: options.write_crash,
                }),
                tracing::info_span!("ops.fs"),
            )
            .await
            {
                Ok(post) => {
                    db.write(async |conn| {
                        operations::record_post(
                            conn,
                            item.item_id,
                            post.hash.as_deref(),
                            post.size,
                            post.mtime,
                        )
                        .await?;
                        Ok::<(), nexus_db::DbError>(())
                    })
                    .await?;
                    #[cfg(any(test, feature = "fault-injection"))]
                    if options.abort_before_done == Some(seq) {
                        return Err(OperationError::Injected);
                    }
                    finish_step(db, item.item_id, ItemStatus::Done, Some(&post), None).await?;
                    result_items.push(result_item(seq, step, ItemStatus::Done, None));
                    any_done = true;
                    #[cfg(any(test, feature = "fault-injection"))]
                    if options.abort_after == Some(seq) {
                        return Err(OperationError::Injected);
                    }
                }
                Err(error) => {
                    if matches!(error, OperationError::Injected) {
                        return Err(error);
                    }
                    finish_step(
                        db,
                        item.item_id,
                        ItemStatus::Failed,
                        None,
                        Some(&error.code()),
                    )
                    .await?;
                    result_items.push(result_item(
                        seq,
                        step,
                        ItemStatus::Failed,
                        Some(error.code()),
                    ));
                    failure = Some(error);
                    break;
                }
            }
        }

        if next_index < plan.steps.len() {
            for (index, step) in plan.steps.iter().enumerate().skip(next_index) {
                let item = &items[index];
                finish_step(db, item.item_id, ItemStatus::Skipped, None, None).await?;
                result_items.push(result_item(item.seq, step, ItemStatus::Skipped, None));
            }
        }

        let status = if failure.is_some() {
            if any_done {
                OperationStatus::PartiallyFailed
            } else {
                OperationStatus::Failed
            }
        } else {
            OperationStatus::Succeeded
        };
        let error_code = failure.as_ref().map(OperationError::code);
        let result = OperationResult {
            op_id,
            status,
            summary: plan.summary.clone(),
            items: result_items,
            approval_id: None,
            approval_required: None,
            error_code,
        };
        finish_operation_and_audit(db, audit_context, op_id, plan, &result, now).await?;
        Ok(result)
    }
}

async fn finish_operation_and_audit(
    db: &Db,
    context: &RequestContext,
    op_id: OperationId,
    plan: &OperationPlan,
    result: &OperationResult,
    now: i64,
) -> Result<(), OperationError> {
    let stored = json!({
        "status": format!("{:?}", result.status),
        "items": result.items.iter().map(|item| json!({
            "seq": item.seq,
            "action": format!("{:?}", item.action),
            "status": format!("{:?}", item.status),
            "error_code": item.error_code,
        })).collect::<Vec<_>>(),
    });
    db.write(async |conn| {
        operations::finish(
            conn,
            op_id,
            &OperationCompletion {
                status: result.status,
                result: Some(stored),
                error_code: result.error_code.as_deref(),
            },
            now,
        )
        .await?;
        let event_type = if result.status == OperationStatus::Succeeded {
            AuditEventType::OpExecuted
        } else {
            AuditEventType::OpFailed
        };
        audit::insert(
            conn,
            &NewAuditEvent {
                ts: now,
                principal: context.principal.to_string(),
                event_type,
                op_id: Some(op_id),
                target: Some(plan.summary.clone()),
                details: Some(json!({
                    "kind": format!("{:?}", plan.kind),
                    "status": format!("{:?}", result.status),
                    "error_code": result.error_code,
                })),
            },
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(())
}

impl Default for Operations {
    fn default() -> Self {
        Self::new()
    }
}

async fn take_snapshot(
    action: &dyn StepAction,
    db: &Db,
    op_id: OperationId,
    seq: i64,
    step: &PlannedStep,
) -> Result<Option<String>, OperationError> {
    action
        .snapshot(SnapshotCall {
            db,
            op_id,
            seq,
            step,
        })
        .await
}

fn expected_matches(expected: &super::plan::ExpectedState, state: &StepState) -> bool {
    expected
        .hash
        .as_ref()
        .is_none_or(|hash| state.hash.as_ref() == Some(hash))
        && expected.size.is_none_or(|size| state.size == Some(size))
        && expected
            .mtime
            .is_none_or(|mtime| state.mtime == Some(mtime))
        && expected.kind.is_none_or(|kind| state.kind == Some(kind))
}

async fn finish_step(
    db: &Db,
    item_id: i64,
    status: ItemStatus,
    post: Option<&StepState>,
    error_code: Option<&str>,
) -> Result<(), OperationError> {
    db.write(async |conn| {
        operations::finish_item(
            conn,
            item_id,
            &ItemCompletion {
                status,
                post_hash: post.and_then(|value| value.hash.as_deref()),
                post_size: post.and_then(|value| value.size),
                post_mtime: post.and_then(|value| value.mtime),
                error_code,
            },
        )
        .await
    })
    .await?;
    Ok(())
}

fn result_item(
    seq: i64,
    step: &PlannedStep,
    status: ItemStatus,
    error_code: Option<String>,
) -> ResultItem {
    ResultItem {
        seq,
        action: step.action,
        status,
        error_code,
    }
}

/// The request as stored for an executed operation. It also records how many steps were planned:
/// steps are written only right before they run, so the startup recovery needs this number to
/// tell that some never started (S5-12).
fn stored_request(plan: &OperationPlan) -> serde_json::Value {
    let mut request = plan.request.clone();
    if let serde_json::Value::Object(fields) = &mut request {
        fields.insert(
            "planned_steps".to_owned(),
            serde_json::json!(plan.steps.len()),
        );
    }
    request
}

/// Creates the database connection used by the pipeline tests.
#[cfg(test)]
pub(crate) async fn test_db() -> (Db, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let db = Db::open(temp.path().join("nexus.db")).await.unwrap();
    db.migrate(
        temp.path().join("backup"),
        nexus_filesystem::natural_sort_key,
    )
    .await
    .unwrap();
    (db, temp)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use nexus_protocol::{ClientInfo, Principal, SessionId};
    use serde_json::Value;

    use super::*;
    use crate::ops::plan::{ExpectedState, PlannedStep};
    use nexus_db::repo::operations::OperationKind;

    fn context() -> RequestContext {
        RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("test", "0.0.0"),
        )
    }

    #[derive(Default)]
    struct FakeAction {
        pre: Vec<StepState>,
        fail_at: Option<i64>,
        delay: Option<Duration>,
        runs: Mutex<Vec<Instant>>,
        calls: Mutex<Vec<(i64, bool)>>,
        states: Mutex<Vec<OperationStatus>>,
    }

    impl StepAction for FakeAction {
        fn pre<'a>(&'a self, _step: &'a PlannedStep) -> StepFuture<'a, StepState> {
            Box::pin(async move { Ok(self.pre.first().cloned().unwrap_or_default()) })
        }

        fn execute<'a>(&'a self, call: StepCall<'a>) -> StepFuture<'a, StepState> {
            Box::pin(async move {
                // The test reads the database: the item must be `pending` and the operation
                // `running` before the action runs.
                let (pending, operation) = {
                    let mut conn = call.db.read().await?;
                    let pending = operations::items(&mut conn, call.op_id)
                        .await?
                        .into_iter()
                        .find(|item| item.seq == call.seq)
                        .is_some_and(|item| item.status == ItemStatus::Pending);
                    let operation = operations::get(&mut conn, call.op_id)
                        .await?
                        .map_or(OperationStatus::Failed, |stored| stored.status);
                    (pending, operation)
                };
                self.calls.lock().unwrap().push((call.seq, pending));
                self.states.lock().unwrap().push(operation);
                if let Some(delay) = self.delay {
                    tokio::time::sleep(delay).await;
                }
                self.runs.lock().unwrap().push(Instant::now());
                if self.fail_at == Some(call.seq) {
                    return Err(OperationError::action(
                        "LOCKED",
                        "the test asked for a failure",
                    ));
                }
                Ok(StepState {
                    hash: Some(vec![u8::try_from(call.seq).unwrap_or(0)]),
                    size: Some(1),
                    mtime: Some(1),
                    kind: None,
                })
            })
        }
    }

    fn plan(steps: usize) -> OperationPlan {
        let mut plan = OperationPlan::new(OperationKind::Move, "test", Value::Null);
        for index in 0..steps {
            plan = plan.step(
                PlannedStep::new(OperationAction::Move)
                    .source(&format!(r"C:\a\{index}"))
                    .target(&format!(r"D:\b\{index}")),
            );
        }
        plan
    }

    async fn status(db: &Db, op_id: OperationId) -> OperationStatus {
        let mut conn = db.read().await.unwrap();
        operations::get(&mut conn, op_id)
            .await
            .unwrap()
            .unwrap()
            .status
    }

    async fn item_statuses(db: &Db, op_id: OperationId) -> Vec<ItemStatus> {
        let mut conn = db.read().await.unwrap();
        operations::items(&mut conn, op_id)
            .await
            .unwrap()
            .into_iter()
            .map(|item| item.status)
            .collect()
    }

    #[tokio::test]
    async fn a_step_is_pending_before_the_action_runs_and_running_becomes_succeeded() {
        let (db, _temp) = test_db().await;
        let operations = Operations::new();
        let action = Arc::new(FakeAction::default());
        let result = operations
            .execute(
                &db,
                &context(),
                &plan(3),
                action.as_ref(),
                &ExecuteOptions::new(),
            )
            .await
            .unwrap();
        assert_eq!(result.status, OperationStatus::Succeeded);
        assert_eq!(status(&db, result.op_id).await, OperationStatus::Succeeded);
        assert_eq!(
            item_statuses(&db, result.op_id).await,
            [ItemStatus::Done, ItemStatus::Done, ItemStatus::Done]
        );
        // The action read the database itself and saw every item as pending and the operation
        // running.
        assert_eq!(
            action.calls.lock().unwrap().clone(),
            [(0, true), (1, true), (2, true)]
        );
        assert_eq!(
            action.states.lock().unwrap().clone(),
            [
                OperationStatus::Running,
                OperationStatus::Running,
                OperationStatus::Running
            ]
        );
    }

    #[tokio::test]
    async fn a_failure_in_the_second_step_leaves_it_partially_failed() {
        let (db, _temp) = test_db().await;
        let operations = Operations::new();
        let action = FakeAction {
            fail_at: Some(1),
            ..FakeAction::default()
        };
        let result = operations
            .execute(&db, &context(), &plan(3), &action, &ExecuteOptions::new())
            .await
            .unwrap();
        assert_eq!(result.status, OperationStatus::PartiallyFailed);
        assert_eq!(
            status(&db, result.op_id).await,
            OperationStatus::PartiallyFailed
        );
        assert_eq!(
            item_statuses(&db, result.op_id).await,
            [ItemStatus::Done, ItemStatus::Failed, ItemStatus::Skipped]
        );
        let mut conn = db.read().await.unwrap();
        let stored = operations::get(&mut conn, result.op_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.error_code.as_deref(), Some("LOCKED"));
        assert!(stored.result.is_some());
    }

    #[tokio::test]
    async fn two_operations_on_the_same_path_run_one_after_the_other() {
        let (db, _temp) = test_db().await;
        let operations = Arc::new(Operations::new());
        let action = Arc::new(FakeAction {
            delay: Some(Duration::from_millis(120)),
            ..FakeAction::default()
        });
        let plan = plan(1);
        let first = {
            let operations = Arc::clone(&operations);
            let action = Arc::clone(&action);
            let db = db.clone();
            let plan = plan.clone();
            tokio::spawn(async move {
                operations
                    .execute(
                        &db,
                        &context(),
                        &plan,
                        action.as_ref(),
                        &ExecuteOptions::new(),
                    )
                    .await
                    .unwrap()
            })
        };
        tokio::time::sleep(Duration::from_millis(20)).await;
        let second = operations
            .execute(
                &db,
                &context(),
                &plan,
                action.as_ref(),
                &ExecuteOptions::new(),
            )
            .await
            .unwrap();
        let first = first.await.unwrap();
        assert_eq!(first.status, OperationStatus::Succeeded);
        assert_eq!(second.status, OperationStatus::Succeeded);
        let runs = action.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 2);
        assert!(
            runs[1].duration_since(runs[0]) >= Duration::from_millis(100),
            "{runs:?}"
        );
    }

    #[tokio::test]
    async fn moving_a_folder_waits_for_a_write_below_it() {
        let (db, _temp) = test_db().await;
        let operations = Arc::new(Operations::new());
        let action = Arc::new(FakeAction {
            delay: Some(Duration::from_millis(120)),
            ..FakeAction::default()
        });
        // The move locks the folder and all its ancestors; the write locks the file, its folder
        // and the same ancestors. Both share the folder, so they must run one after the other.
        let moving = OperationPlan::new(OperationKind::Move, "move the folder", Value::Null).step(
            PlannedStep::new(OperationAction::Move)
                .source(r"C:\a\folder")
                .target(r"C:\a\renamed"),
        );
        let writing = OperationPlan::new(OperationKind::Edit, "write below it", Value::Null)
            .step(PlannedStep::new(OperationAction::Write).target(r"C:\a\folder\sub\file.txt"));
        let run = |plan: OperationPlan| {
            let operations = Arc::clone(&operations);
            let action = Arc::clone(&action);
            let db = db.clone();
            async move {
                operations
                    .execute(
                        &db,
                        &context(),
                        &plan,
                        action.as_ref(),
                        &ExecuteOptions::new(),
                    )
                    .await
                    .unwrap()
            }
        };
        let (first, second) = tokio::join!(run(moving), run(writing));
        assert_eq!(first.status, OperationStatus::Succeeded);
        assert_eq!(second.status, OperationStatus::Succeeded);
        let runs = action.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 2);
        assert!(
            runs[1].duration_since(runs[0]) >= Duration::from_millis(100),
            "the move and the write must not overlap: {runs:?}"
        );
    }

    #[tokio::test]
    async fn writes_in_different_folders_of_one_drive_run_in_parallel() {
        let (db, _temp) = test_db().await;
        let operations = Arc::new(Operations::new());
        let action = Arc::new(FakeAction {
            delay: Some(Duration::from_millis(120)),
            ..FakeAction::default()
        });
        // Both share the ancestors `C:\data` and `C:\`, but only as readers; the folders that
        // change (`a` and `b`) differ, so neither has to wait.
        let left = OperationPlan::new(OperationKind::Edit, "left", Value::Null)
            .step(PlannedStep::new(OperationAction::Write).target(r"C:\data\a\one.txt"));
        let right = OperationPlan::new(OperationKind::Edit, "right", Value::Null)
            .step(PlannedStep::new(OperationAction::Write).target(r"C:\data\b\two.txt"));
        let run = |plan: OperationPlan| {
            let operations = Arc::clone(&operations);
            let action = Arc::clone(&action);
            let db = db.clone();
            async move {
                operations
                    .execute(
                        &db,
                        &context(),
                        &plan,
                        action.as_ref(),
                        &ExecuteOptions::new(),
                    )
                    .await
                    .unwrap()
            }
        };
        let (one, two) = tokio::join!(run(left), run(right));
        assert_eq!(one.status, OperationStatus::Succeeded);
        assert_eq!(two.status, OperationStatus::Succeeded);
        let runs = action.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 2);
        assert!(
            runs[1].duration_since(runs[0]) < Duration::from_millis(100),
            "writes in different folders must not wait for each other: {runs:?}"
        );
    }

    #[tokio::test]
    async fn operations_on_different_paths_run_in_parallel() {
        let (db, _temp) = test_db().await;
        let operations = Arc::new(Operations::new());
        let action = Arc::new(FakeAction {
            delay: Some(Duration::from_millis(120)),
            ..FakeAction::default()
        });
        let left = OperationPlan::new(OperationKind::Move, "left", Value::Null).step(
            PlannedStep::new(OperationAction::Move)
                .source(r"C:\a")
                .target(r"C:\b"),
        );
        let right = OperationPlan::new(OperationKind::Move, "right", Value::Null).step(
            PlannedStep::new(OperationAction::Move)
                .source(r"D:\c")
                .target(r"D:\d"),
        );
        let run = |plan: OperationPlan| {
            let operations = Arc::clone(&operations);
            let action = Arc::clone(&action);
            let db = db.clone();
            async move {
                operations
                    .execute(
                        &db,
                        &context(),
                        &plan,
                        action.as_ref(),
                        &ExecuteOptions::new(),
                    )
                    .await
                    .unwrap()
            }
        };
        let (one, two) = tokio::join!(run(left), run(right));
        assert_eq!(one.status, OperationStatus::Succeeded);
        assert_eq!(two.status, OperationStatus::Succeeded);
        let runs = action.runs.lock().unwrap().clone();
        assert_eq!(runs.len(), 2);
        assert!(
            runs[1].duration_since(runs[0]) < Duration::from_millis(100),
            "different paths must not wait for each other: {runs:?}"
        );
    }

    #[tokio::test]
    async fn swapped_moves_do_not_deadlock() {
        let (db, _temp) = test_db().await;
        let operations = Arc::new(Operations::new());
        let action = Arc::new(FakeAction::default());
        let left = OperationPlan::new(OperationKind::Move, "left", Value::Null).step(
            PlannedStep::new(OperationAction::Move)
                .source(r"C:\a")
                .target(r"C:\b"),
        );
        let right = OperationPlan::new(OperationKind::Move, "right", Value::Null).step(
            PlannedStep::new(OperationAction::Move)
                .source(r"C:\b")
                .target(r"C:\a"),
        );
        let run = |plan: OperationPlan| {
            let operations = Arc::clone(&operations);
            let action = Arc::clone(&action);
            let db = db.clone();
            async move {
                operations
                    .execute(
                        &db,
                        &context(),
                        &plan,
                        action.as_ref(),
                        &ExecuteOptions::new(),
                    )
                    .await
                    .unwrap()
            }
        };
        let (one, two) = tokio::join!(run(left), run(right));
        assert_eq!(one.status, OperationStatus::Succeeded);
        assert_eq!(two.status, OperationStatus::Succeeded);
    }

    #[tokio::test]
    async fn a_preview_only_records_the_plan() {
        let (db, _temp) = test_db().await;
        let operations = Operations::new();
        let action = FakeAction::default();
        let result = operations.preview(&db, &context(), &plan(2)).await.unwrap();
        assert_eq!(result.status, OperationStatus::Previewed);
        assert_eq!(status(&db, result.op_id).await, OperationStatus::Previewed);
        assert!(item_statuses(&db, result.op_id).await.is_empty());
        assert!(action.calls.lock().unwrap().is_empty());
        let mut conn = db.read().await.unwrap();
        let stored = operations::get(&mut conn, result.op_id)
            .await
            .unwrap()
            .unwrap();
        assert!(stored.started_at.is_none());
        assert_eq!(stored.request, Value::Null);
    }

    #[tokio::test]
    async fn more_than_a_thousand_steps_are_rejected_before_any_effect() {
        let (db, _temp) = test_db().await;
        let operations = Operations::new();
        let error = operations
            .execute(
                &db,
                &context(),
                &plan(MAX_STEPS + 1),
                &FakeAction::default(),
                &ExecuteOptions::new(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, OperationError::TooLarge));
        let mut conn = db.read().await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM operations")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn a_changed_hash_is_a_conflict_and_writes_no_item_success() {
        let (db, _temp) = test_db().await;
        let operations = Operations::new();
        let action = FakeAction {
            pre: vec![StepState {
                hash: Some(vec![1, 2]),
                size: Some(2),
                mtime: Some(2),
                kind: None,
            }],
            ..FakeAction::default()
        };
        let plan = OperationPlan::new(OperationKind::Edit, "edit", Value::Null).step(
            PlannedStep::new(OperationAction::Write)
                .source(r"C:\a\file.txt")
                .expect(ExpectedState::hash(vec![9, 9])),
        );
        let result = operations
            .execute(&db, &context(), &plan, &action, &ExecuteOptions::new())
            .await
            .unwrap();
        assert_eq!(result.status, OperationStatus::Failed);
        assert_eq!(item_statuses(&db, result.op_id).await, [ItemStatus::Failed]);
        let mut conn = db.read().await.unwrap();
        let stored = operations::get(&mut conn, result.op_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.error_code.as_deref(), Some("CONFLICT"));
    }

    #[tokio::test]
    async fn agents_are_rejected_before_anything_is_stored() {
        let (db, _temp) = test_db().await;
        let operations = Operations::new();
        let context = RequestContext::new(
            Principal::Agent("test-agent".to_owned()),
            SessionId::new(),
            ClientInfo::new("test", "0.0.0"),
        );
        let error = operations
            .execute(
                &db,
                &context,
                &plan(1),
                &FakeAction::default(),
                &ExecuteOptions::new(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, OperationError::PermissionDenied));
        let mut conn = db.read().await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM operations")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }
}
