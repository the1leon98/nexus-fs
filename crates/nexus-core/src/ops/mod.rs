//! Changing operations: plan, path locks and the write-ahead pipeline.
//!
//! The modules enforce the order from ARCHITECTURE.md 5 and SECURITY.md 6. Callers build an
//! [`OperationPlan`], optionally preview it, and run it with a [`StepAction`] that performs the
//! file system changes (S5-04).

mod locks;
mod pipeline;
mod plan;

pub use locks::{LOCK_TIMEOUT, LockError, LockMode, PathGuard, PathLocks};
pub use pipeline::{
    ExecuteOptions, MAX_PARALLEL, MAX_STEPS, OperationError, OperationResult, Operations,
    ResultItem, StepAction, StepCall, StepFuture, StepState,
};
pub use plan::{ExpectedState, OperationPlan, PlannedStep, path_and_parent};
