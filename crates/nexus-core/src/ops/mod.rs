//! Changing operations: plan, path locks and the write-ahead pipeline.
//!
//! The modules enforce the order from ARCHITECTURE.md 5 and SECURITY.md 6. Callers build an
//! [`OperationPlan`], optionally preview it, and run it with a [`StepAction`] that performs the
//! file system changes (S5-04).

pub(crate) mod history;
mod locks;
mod pipeline;
mod plan;
mod snapshots;
pub mod undo;

pub use locks::{LOCK_TIMEOUT, LockError, LockMode, PathGuard, PathLocks};
pub use pipeline::{
    ExecuteOptions, MAX_PARALLEL, MAX_STEPS, OperationError, OperationResult, Operations,
    ResultItem, SnapshotCall, StepAction, StepCall, StepFuture, StepPayload, StepState,
};
pub use plan::{ExpectedState, OperationPlan, PlannedStep, PreviewDiff, path_and_parent};
pub use snapshots::{
    Clock, DEFAULT_MAX_FILE_BYTES, DEFAULT_RETENTION_MS, DEFAULT_TOTAL_BYTES, RetentionReport,
    SnapshotInfo, SnapshotPolicy, SnapshotRequest, SnapshotStore,
};
