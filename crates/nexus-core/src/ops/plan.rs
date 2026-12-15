//! What an operation plans to do (ARCHITECTURE.md 5).
//!
//! A plan is built before anything changes. It describes the kind, the caller-visible summary
//! (without file content) and one ordered step per change. Every step names the paths it touches,
//! so the pipeline can lock all of them before the first effect.

use nexus_db::repo::operations::{OperationAction, OperationKind};
use nexus_filesystem::{EntryKind, PathKey};

use super::locks::LockMode;
use nexus_protocol::{FileId, OperationId, RootId};
use serde_json::Value;

/// Unified diff attached to an edit plan for the approval preview (S6-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewDiff {
    /// Path of the edited file.
    pub path: String,
    /// Unified diff text, capped at 64 KiB.
    pub text: String,
    /// Whether the diff was truncated.
    pub truncated: bool,
    /// Number of lines added.
    pub added_lines: u64,
    /// Number of lines removed.
    pub removed_lines: u64,
}

/// State that a step expects before it runs.
///
/// `None` means "not checked". The fields match the `pre_*` columns in DATABASE.md 6.9.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpectedState {
    /// Expected BLAKE3 hash of the file content.
    pub hash: Option<Vec<u8>>,
    /// Expected size in bytes.
    pub size: Option<i64>,
    /// Expected modification time in Unix milliseconds.
    pub mtime: Option<i64>,
    /// Expected kind of the entry.
    pub kind: Option<EntryKind>,
}

impl ExpectedState {
    /// Creates an expected state that only checks the hash.
    #[must_use]
    pub fn hash(hash: impl Into<Vec<u8>>) -> Self {
        Self {
            hash: Some(hash.into()),
            ..Self::default()
        }
    }
}

/// One planned change (DATABASE.md 6.9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedStep {
    /// What happens.
    pub action: OperationAction,
    /// Stable identifier of the entry, when it has one.
    pub entry_uid: Option<FileId>,
    /// Source path, absolute at the time of the plan.
    pub src_path: Option<String>,
    /// Target path.
    pub dst_path: Option<String>,
    /// State this step expects before it runs.
    pub expected: Option<ExpectedState>,
    /// Whether a snapshot of the target is taken before the step runs (S5-05).
    pub snapshot: bool,
    /// Whether an existing target file may be replaced (only file over file).
    pub replace: bool,
    /// Path keys this step needs locked and how, in no particular order.
    pub locks: Vec<(String, LockMode)>,
}

impl PlannedStep {
    /// Creates a step without paths.
    #[must_use]
    pub fn new(action: OperationAction) -> Self {
        Self {
            action,
            entry_uid: None,
            src_path: None,
            dst_path: None,
            expected: None,
            snapshot: false,
            replace: false,
            locks: Vec::new(),
        }
    }

    /// Sets the stable entry identifier.
    #[must_use]
    pub fn entry_uid(mut self, uid: FileId) -> Self {
        self.entry_uid = Some(uid);
        self
    }

    /// Sets the source path and locks it together with all of its ancestors.
    #[must_use]
    pub fn source(mut self, path: &str) -> Self {
        self.src_path = Some(path.to_owned());
        self.locks.extend(path_and_parent(path));
        self
    }

    /// Sets the target path and locks it together with all of its ancestors.
    #[must_use]
    pub fn target(mut self, path: &str) -> Self {
        self.dst_path = Some(path.to_owned());
        self.locks.extend(path_and_parent(path));
        self
    }

    /// Adds another path to the lock set.
    #[must_use]
    pub fn lock(mut self, path: &str) -> Self {
        self.locks.extend(path_and_parent(path));
        self
    }

    /// Sets the expected state.
    #[must_use]
    pub fn expect(mut self, expected: ExpectedState) -> Self {
        self.expected = Some(expected);
        self
    }

    /// Takes a snapshot of an existing target before the step runs.
    #[must_use]
    pub fn with_snapshot(mut self) -> Self {
        self.snapshot = true;
        self
    }

    /// Allows an existing target file to be replaced.
    #[must_use]
    pub fn replace_target(mut self) -> Self {
        self.replace = true;
        self
    }
}

/// Everything the pipeline needs to run one operation.
#[derive(Debug, Clone, PartialEq)]
pub struct OperationPlan {
    /// What the operation does.
    pub kind: OperationKind,
    /// Storage root of the operation, if any.
    pub root_id: Option<RootId>,
    /// Human-readable summary, for example "3 files to D:\Archive".
    pub summary: String,
    /// Parameters without file content (DATABASE.md 6.8).
    pub request: Value,
    /// The operation that this one reverses, for an undo operation.
    pub undo_of: Option<OperationId>,
    /// Ordered steps.
    pub steps: Vec<PlannedStep>,
    /// Unified diff of a text edit, when the plan came from `files.edit`.
    pub preview_diff: Option<PreviewDiff>,
    /// Number of entries affected, including children of copied or moved folders.
    pub affected_count: usize,
}

impl OperationPlan {
    /// Creates a plan with no steps.
    #[must_use]
    pub fn new(kind: OperationKind, summary: impl Into<String>, request: Value) -> Self {
        Self {
            kind,
            root_id: None,
            summary: summary.into(),
            request,
            undo_of: None,
            steps: Vec::new(),
            preview_diff: None,
            affected_count: 0,
        }
    }

    /// Attaches a unified diff for the approval preview.
    #[must_use]
    pub fn preview_diff(mut self, diff: PreviewDiff) -> Self {
        self.preview_diff = Some(diff);
        self
    }

    /// Sets how many entries the operation affects, including copied or moved children.
    #[must_use]
    pub fn affected_count(mut self, count: usize) -> Self {
        self.affected_count = count;
        self
    }

    /// Sets the storage root.
    #[must_use]
    pub fn root(mut self, root_id: RootId) -> Self {
        self.root_id = Some(root_id);
        self
    }

    /// Marks the operation as the reversal of an earlier one.
    #[must_use]
    pub fn undo_of(mut self, op_id: OperationId) -> Self {
        self.undo_of = Some(op_id);
        self
    }

    /// Appends one step.
    #[must_use]
    pub fn step(mut self, step: PlannedStep) -> Self {
        self.steps.push(step);
        self
    }

    /// Returns every path key the whole operation needs, with its lock mode.
    #[must_use]
    pub fn lock_keys(&self) -> Vec<(String, LockMode)> {
        self.steps
            .iter()
            .flat_map(|step| step.locks.iter().cloned())
            .collect()
    }
}

/// Returns the key of a path and of every folder above it, up to the drive root.
///
/// The ancestors are included because creating, renaming, moving or deleting an entry changes the
/// listing of all folders above it. The path and its folder are locked exclusively, every folder
/// further up shared: an operation on a folder and one below it wait for each other, while
/// operations in unrelated folders run in parallel (S5-04). The pipeline sorts and merges the
/// keys, so the order here does not matter.
#[must_use]
pub fn path_and_parent(path: &str) -> Vec<(String, LockMode)> {
    let mut keys = Vec::new();
    let trimmed = path.trim_end_matches('\\');
    let mut current = if trimmed.len() == 2 && trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_owned()
    };
    loop {
        let key = PathKey::of(&current).as_str().to_owned();
        if !keys.iter().any(|(known, _)| *known == key) {
            let mode = if keys.len() < 2 {
                LockMode::Exclusive
            } else {
                LockMode::Shared
            };
            keys.push((key, mode));
        }
        let Some((parent, _)) = current.rsplit_once('\\') else {
            break;
        };
        let parent = if parent.len() == 2 && parent.ends_with(':') {
            format!("{parent}\\")
        } else {
            parent.to_owned()
        };
        if parent == current {
            break;
        }
        current = parent;
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_locks_itself_and_its_ancestors() {
        let owned = |values: &[(&str, LockMode)]| -> Vec<(String, LockMode)> {
            values
                .iter()
                .map(|(key, mode)| ((*key).to_owned(), *mode))
                .collect()
        };
        let keys = path_and_parent(r"C:\Users\Test\file.txt");
        assert_eq!(
            keys,
            owned(&[
                (r"C:\USERS\TEST\FILE.TXT", LockMode::Exclusive),
                (r"C:\USERS\TEST", LockMode::Exclusive),
                (r"C:\USERS", LockMode::Shared),
                (r"C:\", LockMode::Shared),
            ])
        );
        let root = path_and_parent(r"C:\file.txt");
        assert_eq!(
            root,
            owned(&[
                (r"C:\FILE.TXT", LockMode::Exclusive),
                (r"C:\", LockMode::Exclusive)
            ])
        );
        let drive = path_and_parent(r"C:\");
        assert_eq!(drive, owned(&[(r"C:\", LockMode::Exclusive)]));
    }

    #[test]
    fn a_plan_collects_the_keys_of_all_steps() {
        let plan = OperationPlan::new(OperationKind::Move, "two moves", Value::Null)
            .step(
                PlannedStep::new(OperationAction::Move)
                    .source(r"C:\a\one")
                    .target(r"D:\b\one"),
            )
            .step(
                PlannedStep::new(OperationAction::Move)
                    .source(r"C:\a\two")
                    .target(r"D:\b\two"),
            );
        let keys: Vec<String> = plan.lock_keys().into_iter().map(|(key, _)| key).collect();
        assert!(keys.contains(&r"C:\A\ONE".to_owned()));
        assert!(keys.contains(&r"D:\B\TWO".to_owned()));
        assert!(keys.contains(&r"C:\A".to_owned()));
        // Two steps on C: and two on D:, each with path, folder and drive root.
        assert_eq!(keys.len(), 12);
    }
}
