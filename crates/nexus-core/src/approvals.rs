//! Approval workflow for agent write operations (ARCHITECTURE.md 6.2, SECURITY.md 3, S6-05).
//!
//! An agent write with grant mode `approval_required` is checked, planned and stored as an
//! operation with status `pending_approval`, together with its steps and `pre_*` values and an
//! `approvals` row. Content that an operation needs later is staged below
//! `<data folder>\safety\pending`; the database stores only the relative name and never the bytes.
//! A human in the desktop app approves or rejects. Approval re-checks the current state against the
//! stored `pre_*` values under the path locks before any snapshot or file change.

use std::fmt::Debug;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use nexus_db::Db;
use nexus_db::repo::approvals::{
    self as approval_repo, Approval, ApprovalRisk, ApprovalStatus, NewApproval,
};
use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};
use nexus_db::repo::operations::{
    self, ItemCompletion, ItemStatus, Operation, OperationAction, OperationItem, OperationKind,
    OperationStatus,
};
use nexus_filesystem::{
    EntryKind, FsError, Links, NormalizedPath, RootHandle, delete_snapshot_file, ensure_dir_exists,
    read_range, stat, write_atomic,
};
use nexus_protocol::{
    ApprovalDecision, ApprovalDiffDto, ApprovalDto, ApprovalPathDto, ApprovalPreviewDto,
    ApprovalReasonDto, ApprovalRiskDto, ApprovalSizesDto, ApprovalStatsDto, ApprovalStatusDto,
    ApprovalsDecideParams, ApprovalsDecideResult, ApprovalsListParams, ApprovalsListResult,
    ErrorCode, Event, NexusError, OperationId, OperationResultDto, OperationStatusDto, Principal,
    SessionId,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::audit::now_ms;
use crate::context::{ClientInfo, RequestContext};
use crate::error::{Result, blocking, db_error, fs_error};
use crate::events::EventBus;
use crate::files::write::{self, FileAction, Payload, action_dto};
use crate::ops::{
    ExpectedState, LOCK_TIMEOUT, OperationError, OperationPlan, PlannedStep, PreviewDiff,
    StepAction, StepPayload, StepState,
};
use crate::permissions::{self, Permission};
use crate::{Core, roots};

/// Lifetime of an approval request: 24 hours.
pub const APPROVAL_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// How often the background task expires due approvals.
pub const APPROVAL_CHECK_INTERVAL: Duration = Duration::from_secs(60);
/// Maximum size of a preview diff.
pub const DIFF_LIMIT_BYTES: usize = 64 * 1024;
/// Maximum length of an agent reason in characters.
pub const MAX_REASON_CHARS: usize = 500;
const DIFF_TRUNCATED_HINT: &str = "\n[diff truncated at 64 KiB]\n";

/// Time source for approvals. Tests replace it instead of waiting for real time.
pub trait Clock: Debug + Send + Sync {
    /// Current time in Unix milliseconds.
    fn now_ms(&self) -> i64;
}

/// The system clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        now_ms()
    }
}

/// A clock that tests can set and advance without waiting.
#[derive(Debug)]
pub struct TestClock {
    now: AtomicI64,
}

impl TestClock {
    /// Creates a test clock at the given Unix milliseconds.
    #[must_use]
    pub const fn new(now_ms: i64) -> Self {
        Self {
            now: AtomicI64::new(now_ms),
        }
    }

    /// Sets the clock to an absolute time.
    pub fn set(&self, now_ms: i64) {
        self.now.store(now_ms, Ordering::SeqCst);
    }

    /// Moves the clock forward by `millis`.
    pub fn advance(&self, millis: i64) {
        self.now.fetch_add(millis, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now_ms(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
}

/// Folder for content of operations that still wait for a decision.
#[derive(Debug, Clone)]
pub(crate) struct PendingStore {
    base: NormalizedPath,
}

impl PendingStore {
    pub(crate) fn new(data_dir: &Path) -> Result<Self> {
        let text = data_dir.to_str().ok_or_else(|| {
            NexusError::new(ErrorCode::Internal, "The data folder is not valid Unicode")
        })?;
        let base = NormalizedPath::parse(text)
            .and_then(|path| NormalizedPath::join_relative(&path, r"safety\pending"))
            .map_err(|error| fs_error(error.into()))?;
        Ok(Self { base })
    }

    async fn stage(
        &self,
        op_id: OperationId,
        seq: i64,
        bytes: Vec<u8>,
    ) -> std::result::Result<String, OperationError> {
        let name = format!("{op_id}-{seq}.bin");
        let base = self.base.clone();
        let file_name = name.clone();
        blocking(move || {
            let dir = ensure_dir_exists(&base).map_err(fs_error)?;
            write_atomic(&dir, &file_name, &bytes).map_err(fs_error)?;
            Ok(name)
        })
        .await
        .map_err(OperationError::Protocol)
    }

    /// Reads a staged payload and checks it against the hash taken when it was staged.
    ///
    /// Another program could change the file in the data folder while the approval waits; the
    /// human approved the bytes of the preview, so other bytes are refused with `CONFLICT`.
    async fn load(
        &self,
        relative: &str,
        expected_hash: &[u8],
    ) -> std::result::Result<Vec<u8>, OperationError> {
        let base = self.base.clone();
        let relative = relative.to_owned();
        let bytes = blocking(move || {
            let root = RootHandle::open(&base).map_err(fs_error)?;
            let scoped = root.scope(&relative, Links::Deny).map_err(fs_error)?;
            let metadata = stat(&scoped).map_err(fs_error)?;
            if metadata.kind != EntryKind::File {
                return Err(NexusError::new(
                    ErrorCode::Internal,
                    "A staged approval payload is not a file",
                ));
            }
            let size = metadata.size.unwrap_or(0);
            let max = usize::try_from(size).unwrap_or(usize::MAX);
            let part = read_range(&scoped, 0, max).map_err(fs_error)?;
            if part.truncated {
                return Err(NexusError::new(
                    ErrorCode::Internal,
                    "A staged approval payload changed",
                ));
            }
            Ok(part.bytes)
        })
        .await
        .map_err(OperationError::Protocol)?;
        if nexus_filesystem::hash_bytes(&bytes).as_bytes().as_slice() != expected_hash {
            tracing::warn!("a staged approval payload no longer matches its hash");
            return Err(OperationError::Conflict);
        }
        Ok(bytes)
    }

    async fn remove(&self, relative: &str) {
        let base = self.base.clone();
        let relative = relative.to_owned();
        let result =
            tokio::task::spawn_blocking(move || match delete_snapshot_file(&base, &relative) {
                Ok(()) | Err(FsError::NotFound) => Ok::<(), FsError>(()),
                Err(error) => Err(error),
            })
            .await;
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(?error, "could not remove a staged approval payload"),
            Err(error) => tracing::warn!(?error, "staged approval cleanup task failed"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredKind {
    File,
    Dir,
    Symlink,
    Junction,
    ReparseOther,
}

impl StoredKind {
    const fn from_entry(kind: EntryKind) -> Self {
        match kind {
            EntryKind::File => Self::File,
            EntryKind::Dir => Self::Dir,
            EntryKind::Symlink => Self::Symlink,
            EntryKind::Junction => Self::Junction,
            EntryKind::ReparseOther => Self::ReparseOther,
        }
    }

    const fn to_entry(self) -> EntryKind {
        match self {
            Self::File => EntryKind::File,
            Self::Dir => EntryKind::Dir,
            Self::Symlink => EntryKind::Symlink,
            Self::Junction => EntryKind::Junction,
            Self::ReparseOther => EntryKind::ReparseOther,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredStepMeta {
    #[serde(default)]
    expected_hash: Option<Vec<u8>>,
    #[serde(default)]
    expected_size: Option<i64>,
    #[serde(default)]
    expected_mtime: Option<i64>,
    #[serde(default)]
    expected_kind: Option<StoredKind>,
    #[serde(default)]
    snapshot: bool,
    #[serde(default)]
    replace: bool,
    #[serde(default)]
    pre_kind: Option<StoredKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum StoredPayload {
    None,
    /// `hash` is the BLAKE3 hash of the bytes that the preview showed (review S6-05).
    Staged {
        relative: String,
        hash: Vec<u8>,
    },
    Snapshot {
        relative: String,
        hash: Vec<u8>,
    },
}

fn risk_to_db(risk: ApprovalRiskDto) -> ApprovalRisk {
    match risk {
        ApprovalRiskDto::Low => ApprovalRisk::Low,
        ApprovalRiskDto::Medium => ApprovalRisk::Medium,
        ApprovalRiskDto::High => ApprovalRisk::High,
    }
}

const fn risk_dto(risk: ApprovalRisk) -> ApprovalRiskDto {
    match risk {
        ApprovalRisk::Low => ApprovalRiskDto::Low,
        ApprovalRisk::Medium => ApprovalRiskDto::Medium,
        ApprovalRisk::High => ApprovalRiskDto::High,
    }
}

const fn approval_status_dto(status: ApprovalStatus) -> ApprovalStatusDto {
    match status {
        ApprovalStatus::Pending => ApprovalStatusDto::Pending,
        ApprovalStatus::Approved => ApprovalStatusDto::Approved,
        ApprovalStatus::Rejected => ApprovalStatusDto::Rejected,
        ApprovalStatus::Expired => ApprovalStatusDto::Expired,
    }
}

fn approval_dto(approval: Approval) -> Result<ApprovalDto> {
    let preview: ApprovalPreviewDto =
        serde_json::from_value(approval.preview).map_err(|error| {
            tracing::error!(?error, "stored approval preview is invalid");
            NexusError::new(ErrorCode::Internal, "The approval preview is invalid")
        })?;
    Ok(ApprovalDto {
        approval_id: approval.approval_id,
        op_id: approval.op_id,
        requested_by: approval.requested_by,
        risk: risk_dto(approval.risk),
        preview,
        status: approval_status_dto(approval.status),
        decided_by: approval.decided_by,
        decided_at: approval.decided_at,
        expires_at: approval.expires_at,
        created_at: approval.created_at,
    })
}

fn reason_length(preview: &Value) -> u64 {
    preview
        .get("reason")
        .and_then(|reason| reason.get("length"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

fn expected_matches(expected: &ExpectedState, state: &StepState) -> bool {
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

/// Validates and returns an agent reason, at most 500 characters.
pub(crate) fn validate_reason(reason: Option<&str>) -> Result<Option<String>> {
    let Some(reason) = reason else {
        return Ok(None);
    };
    if reason.chars().count() > MAX_REASON_CHARS {
        return Err(NexusError::new(
            ErrorCode::InvalidArgument,
            "The reason must have at most 500 characters",
        )
        .with_details(json!({ "reason": "invalid_reason" })));
    }
    Ok(Some(reason.to_owned()))
}

/// Builds a bounded unified diff with a simple line-based algorithm (no extra dependency).
pub(crate) fn unified_diff(path: &str, old: &str, new: &str) -> PreviewDiff {
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    let mut prefix = 0;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old_lines.len().saturating_sub(prefix)
        && suffix < new_lines.len().saturating_sub(prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let old_mid_end = old_lines.len() - suffix;
    let new_mid_end = new_lines.len() - suffix;
    let removed = old_mid_end - prefix;
    let added = new_mid_end - prefix;

    let context = 3;
    let old_start = prefix.saturating_sub(context);
    let old_end = (old_mid_end + context).min(old_lines.len());
    let new_start = prefix.saturating_sub(context);
    let new_end = (new_mid_end + context).min(new_lines.len());
    let old_count = old_end - old_start;
    let new_count = new_end - new_start;

    let mut text = format!("--- a/{path}\n+++ b/{path}\n");
    text.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        old_start + 1,
        old_count,
        new_start + 1,
        new_count
    ));

    let mut truncated = false;
    let push = |text: &mut String, prefix: char, line: &str| -> bool {
        let mut piece = String::with_capacity(line.len() + 2);
        piece.push(prefix);
        piece.push_str(line);
        if !piece.ends_with('\n') {
            piece.push('\n');
        }
        if text.len().saturating_add(piece.len()) > DIFF_LIMIT_BYTES {
            return false;
        }
        text.push_str(&piece);
        true
    };

    'outer: {
        for line in &old_lines[old_start..prefix] {
            if !push(&mut text, ' ', line) {
                truncated = true;
                break 'outer;
            }
        }
        for line in &old_lines[prefix..old_mid_end] {
            if !push(&mut text, '-', line) {
                truncated = true;
                break 'outer;
            }
        }
        for line in &new_lines[prefix..new_mid_end] {
            if !push(&mut text, '+', line) {
                truncated = true;
                break 'outer;
            }
        }
        for line in &old_lines[old_mid_end..old_end] {
            if !push(&mut text, ' ', line) {
                truncated = true;
                break 'outer;
            }
        }
    }

    if truncated {
        let keep = DIFF_LIMIT_BYTES.saturating_sub(DIFF_TRUNCATED_HINT.len());
        let mut cut = keep.min(text.len());
        while cut > 0 && !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str(DIFF_TRUNCATED_HINT);
    }

    PreviewDiff {
        path: path.to_owned(),
        text,
        truncated,
        added_lines: u64::try_from(added).unwrap_or(u64::MAX),
        removed_lines: u64::try_from(removed).unwrap_or(u64::MAX),
    }
}

fn build_preview(
    plan: &OperationPlan,
    pre_states: &[StepState],
    payloads: &[StepPayload],
    reason: Option<&str>,
    claimed_display: Option<nexus_protocol::ClientDisplayDto>,
) -> Result<ApprovalPreviewDto> {
    let mut paths = Vec::with_capacity(plan.steps.len());
    let mut files = 0_u64;
    let mut folders = 0_u64;
    let mut before_total = 0_u64;
    let mut after_total = 0_u64;
    for (index, step) in plan.steps.iter().enumerate() {
        let pre = pre_states.get(index).cloned().unwrap_or_default();
        let path = step
            .dst_path
            .clone()
            .or_else(|| step.src_path.clone())
            .unwrap_or_default();
        let source_path = match step.action {
            OperationAction::Rename | OperationAction::Move | OperationAction::Copy => {
                step.src_path.clone()
            }
            _ => None,
        };
        let size_before = pre.size.and_then(|size| u64::try_from(size).ok());
        let payload_size = match payloads.get(index) {
            Some(StepPayload::Bytes(bytes)) => Some(u64::try_from(bytes.len()).unwrap_or(u64::MAX)),
            _ => None,
        };
        let size_after = match step.action {
            OperationAction::Write | OperationAction::Create => payload_size.or(size_before),
            OperationAction::Mkdir => None,
            _ => size_before,
        };
        let is_dir =
            matches!(step.action, OperationAction::Mkdir) || pre.kind == Some(EntryKind::Dir);
        if is_dir {
            folders = folders.saturating_add(1);
        } else {
            files = files.saturating_add(1);
        }
        before_total = before_total.saturating_add(size_before.unwrap_or(0));
        after_total = after_total.saturating_add(size_after.unwrap_or(0));
        paths.push(ApprovalPathDto {
            path,
            source_path,
            action: action_dto(step.action),
            size_before,
            size_after,
        });
    }
    let diff = plan.preview_diff.as_ref().map(|diff| ApprovalDiffDto {
        path: diff.path.clone(),
        text: diff.text.clone(),
        truncated: diff.truncated,
        limit_bytes: u64::try_from(DIFF_LIMIT_BYTES).unwrap_or(65_536),
    });
    let (added_lines, removed_lines) = plan
        .preview_diff
        .as_ref()
        .map_or((0, 0), |diff| (diff.added_lines, diff.removed_lines));
    Ok(ApprovalPreviewDto {
        paths,
        sizes: ApprovalSizesDto {
            before_bytes: before_total,
            after_bytes: after_total,
        },
        stats: ApprovalStatsDto {
            files,
            folders,
            entries: u64::try_from(plan.affected_count.max(plan.steps.len())).unwrap_or(u64::MAX),
            added_lines,
            removed_lines,
        },
        diff,
        reason: reason.map(|text| ApprovalReasonDto {
            text: text.to_owned(),
            untrusted: true,
            length: u32::try_from(text.chars().count()).unwrap_or(u32::MAX),
        }),
        claimed_display,
    })
}

async fn target_has_hardlink(plan: &OperationPlan) -> std::result::Result<bool, OperationError> {
    let paths: Vec<String> = plan
        .steps
        .iter()
        .filter_map(|step| step.dst_path.clone())
        .collect();
    tokio::task::spawn_blocking(move || -> std::result::Result<bool, OperationError> {
        for text in paths {
            let path = NormalizedPath::parse(&text)
                .map_err(|error| OperationError::Storage(error.into()))?;
            let (parent, name) = split_parent(&path)?;
            let root = match RootHandle::open(&parent) {
                Ok(root) => root,
                Err(FsError::NotFound) => continue,
                Err(error) => return Err(OperationError::Storage(error)),
            };
            let scoped = match root.scope(&name, Links::Deny) {
                Ok(scoped) => scoped,
                Err(FsError::NotFound) => continue,
                Err(error) => return Err(OperationError::Storage(error)),
            };
            let metadata = stat(&scoped).map_err(OperationError::Storage)?;
            if metadata.kind == EntryKind::File && metadata.link_count > 1 {
                return Ok(true);
            }
        }
        Ok(false)
    })
    .await
    .map_err(|error| {
        OperationError::action("INTERNAL", format!("a blocking task failed: {error}"))
    })?
}

fn split_parent(
    path: &NormalizedPath,
) -> std::result::Result<(NormalizedPath, String), OperationError> {
    let text = path.as_str();
    let Some((parent, name)) = text.rsplit_once('\\') else {
        return Err(OperationError::action(
            "INVALID_ARGUMENT",
            "the stored path has no folder",
        ));
    };
    let parent = if parent.len() == 2 && parent.ends_with(':') {
        format!("{parent}\\")
    } else {
        parent.to_owned()
    };
    let parent =
        NormalizedPath::parse(&parent).map_err(|error| OperationError::Storage(error.into()))?;
    Ok((parent, name.to_owned()))
}

fn base_risk(plan: &OperationPlan) -> ApprovalRiskDto {
    match plan.kind {
        OperationKind::CreateFile | OperationKind::CreateDir => ApprovalRiskDto::Low,
        _ => ApprovalRiskDto::Medium,
    }
}

/// Stores an operation with `pending_approval`, its steps/pre-values and an approval row (S6-05).
pub(crate) async fn request_approval(
    core: &Core,
    context: &RequestContext,
    plan: &OperationPlan,
    action: &dyn StepAction,
    reason: Option<&str>,
) -> std::result::Result<crate::ops::OperationResult, OperationError> {
    if plan.steps.len() > crate::ops::MAX_STEPS {
        return Err(OperationError::TooLarge);
    }
    let _locks = core
        .operations
        .locks()
        .acquire(&plan.lock_keys(), LOCK_TIMEOUT)
        .await?;

    let mut pre_states = Vec::with_capacity(plan.steps.len());
    for step in &plan.steps {
        let state = action.pre_for_approval(step).await?;
        if let Some(expected) = &step.expected
            && !expected_matches(expected, &state)
        {
            return Err(OperationError::Conflict);
        }
        pre_states.push(state);
    }

    let op_id = OperationId::new();
    let approval_id = uuid::Uuid::now_v7().to_string();
    let mut step_payloads = Vec::with_capacity(plan.steps.len());
    let mut stored_payloads = Vec::with_capacity(plan.steps.len());
    let mut staged: Vec<String> = Vec::new();
    for (index, step) in plan.steps.iter().enumerate() {
        let seq = i64::try_from(index).unwrap_or(i64::MAX);
        let payload = action.payload(seq);
        match &payload {
            StepPayload::Bytes(bytes) => {
                match core.pending_payloads.stage(op_id, seq, bytes.clone()).await {
                    Ok(relative) => {
                        staged.push(relative.clone());
                        stored_payloads.push(StoredPayload::Staged {
                            relative,
                            hash: nexus_filesystem::hash_bytes(bytes).as_bytes().to_vec(),
                        });
                    }
                    Err(error) => {
                        for relative in &staged {
                            core.pending_payloads.remove(relative).await;
                        }
                        return Err(error);
                    }
                }
            }
            StepPayload::Snapshot { relative, hash } => {
                stored_payloads.push(StoredPayload::Snapshot {
                    relative: relative.clone(),
                    hash: hash.clone(),
                });
            }
            StepPayload::None => stored_payloads.push(StoredPayload::None),
        }
        let _ = step;
        step_payloads.push(payload);
    }

    let preview = match build_preview(
        plan,
        &pre_states,
        &step_payloads,
        reason,
        context.client.display.as_ref().map(bounded_display),
    ) {
        Ok(preview) => preview,
        Err(error) => {
            for relative in &staged {
                core.pending_payloads.remove(relative).await;
            }
            return Err(OperationError::Protocol(error));
        }
    };
    let preview_json = match serde_json::to_value(&preview) {
        Ok(value) => value,
        Err(_) => {
            for relative in &staged {
                core.pending_payloads.remove(relative).await;
            }
            return Err(OperationError::action(
                "INTERNAL",
                "could not serialize the preview",
            ));
        }
    };
    let hardlink = match target_has_hardlink(plan).await {
        Ok(value) => value,
        Err(error) => {
            for relative in &staged {
                core.pending_payloads.remove(relative).await;
            }
            return Err(error);
        }
    };
    let risk = if hardlink || plan.affected_count > 100 {
        ApprovalRiskDto::High
    } else {
        base_risk(plan)
    };

    let stored_steps: Vec<StoredStepMeta> = plan
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| StoredStepMeta {
            expected_hash: step.expected.as_ref().and_then(|value| value.hash.clone()),
            expected_size: step.expected.as_ref().and_then(|value| value.size),
            expected_mtime: step.expected.as_ref().and_then(|value| value.mtime),
            expected_kind: step
                .expected
                .as_ref()
                .and_then(|value| value.kind)
                .map(StoredKind::from_entry),
            snapshot: step.snapshot,
            replace: step.replace,
            pre_kind: pre_states
                .get(index)
                .and_then(|state| state.kind)
                .map(StoredKind::from_entry),
        })
        .collect();

    let mut request = match plan.request.clone() {
        value @ serde_json::Value::Object(_) => value,
        _ => json!({}),
    };
    if let serde_json::Value::Object(fields) = &mut request {
        fields.insert(
            "planned_steps".to_owned(),
            serde_json::to_value(&stored_steps).unwrap_or(Value::Null),
        );
        fields.insert(
            "approval_payloads".to_owned(),
            serde_json::to_value(&stored_payloads).unwrap_or(Value::Null),
        );
    }

    let now = core.clock.now_ms();
    let expires_at = now.saturating_add(APPROVAL_TTL_MS);
    let requested_by = context.principal.to_string();
    let stored = core
        .db
        .write(async |conn| {
            operations::create(
                conn,
                &operations::NewOperation {
                    op_id,
                    kind: plan.kind,
                    status: OperationStatus::PendingApproval,
                    principal: requested_by.clone(),
                    session_id: context.session_id.to_string(),
                    root_id: plan.root_id,
                    summary: plan.summary.clone(),
                    request: request.clone(),
                    created_at: now,
                    undo_of: plan.undo_of,
                },
            )
            .await?;
            for (index, step) in plan.steps.iter().enumerate() {
                let pre = pre_states.get(index).cloned().unwrap_or_default();
                operations::add_item(
                    conn,
                    &operations::NewOperationItem {
                        op_id,
                        seq: i64::try_from(index).unwrap_or(i64::MAX),
                        action: step.action,
                        entry_uid: step.entry_uid,
                        src_path: step.src_path.as_deref(),
                        dst_path: step.dst_path.as_deref(),
                        pre_hash: pre.hash.as_deref(),
                        pre_size: pre.size,
                        pre_mtime: pre.mtime,
                        snapshot_id: None,
                    },
                )
                .await?;
            }
            approval_repo::insert(
                conn,
                &NewApproval {
                    approval_id: approval_id.clone(),
                    op_id,
                    requested_by: requested_by.clone(),
                    risk: risk_to_db(risk),
                    preview: preview_json,
                    expires_at,
                    created_at: now,
                },
            )
            .await?;
            Ok(())
        })
        .await;
    if let Err(error) = stored {
        for relative in &staged {
            core.pending_payloads.remove(relative).await;
        }
        return Err(OperationError::Database(error));
    }

    core.events.send(Event::ApprovalCreated {
        approval_id: approval_id.clone(),
        op_id,
        requested_by,
        risk,
        expires_at,
    });

    Ok(crate::ops::OperationResult {
        op_id,
        status: OperationStatus::PendingApproval,
        summary: plan.summary.clone(),
        items: plan
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| crate::ops::ResultItem {
                seq: i64::try_from(index).unwrap_or(i64::MAX),
                action: step.action,
                status: ItemStatus::Pending,
                error_code: None,
            })
            .collect(),
        approval_id: Some(approval_id),
        approval_required: None,
        error_code: None,
    })
}

/// `approvals.list` (only `user:desktop`, enforced by the dispatcher).
pub(crate) async fn list(
    core: &Core,
    _context: &RequestContext,
    _params: ApprovalsListParams,
) -> Result<ApprovalsListResult> {
    expire_overdue(core).await?;
    let rows = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        approval_repo::pending(&mut conn).await.map_err(db_error)?
    };
    let approvals = rows
        .into_iter()
        .map(approval_dto)
        .collect::<Result<Vec<_>>>()?;
    Ok(ApprovalsListResult { approvals })
}

fn conflict_error() -> NexusError {
    NexusError::new(ErrorCode::Conflict, "The approval was already decided")
        .with_details(json!({ "reason": "already_decided" }))
}

fn expired_error() -> NexusError {
    NexusError::new(ErrorCode::ApprovalExpired, "The approval has expired")
        .with_details(json!({ "reason": "expired" }))
}

fn not_found_error() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The approval does not exist")
}

/// `approvals.decide` (only `user:desktop`, enforced by the dispatcher).
pub(crate) async fn decide(
    core: &Core,
    context: &RequestContext,
    params: ApprovalsDecideParams,
) -> Result<ApprovalsDecideResult> {
    expire_overdue(core).await?;
    let note_length = params.note.as_ref().map_or(0, |note| {
        u64::try_from(note.chars().count()).unwrap_or(u64::MAX)
    });
    let now = core.clock.now_ms();

    let (approval, operation, items) = load_decision_state(core, &params.approval_id).await?;
    if params.decision == ApprovalDecision::Approve && !approval_permitted(core, &operation).await?
    {
        return Err(permissions::denied());
    }
    match approval.status {
        ApprovalStatus::Pending => {}
        ApprovalStatus::Expired => return Err(expired_error()),
        ApprovalStatus::Approved | ApprovalStatus::Rejected => return Err(conflict_error()),
    }
    if operation.status != OperationStatus::PendingApproval {
        return Err(conflict_error());
    }
    if now >= approval.expires_at {
        expire_overdue(core).await?;
        return Err(expired_error());
    }

    match params.decision {
        ApprovalDecision::Approve => {
            let (plan, action, pre_kinds, payload_descs) =
                reconstruct(core, &operation, &items).await?;
            let decided_by = context.principal.to_string();
            let claimed = core
                .db
                .write(async |conn| {
                    if !approval_repo::decide(
                        conn,
                        &params.approval_id,
                        ApprovalStatus::Approved,
                        &decided_by,
                        now,
                    )
                    .await?
                    {
                        return Ok(false);
                    }
                    operations::transition(conn, operation.op_id, OperationStatus::Approved, now)
                        .await?;
                    audit::insert(
                        conn,
                        &NewAuditEvent {
                            ts: now,
                            principal: context.principal.to_string(),
                            event_type: AuditEventType::ApprovalDecided,
                            op_id: Some(operation.op_id),
                            target: Some(params.approval_id.clone()),
                            details: Some(json!({
                                "approval_id": params.approval_id,
                                "decision": "approve",
                                "status": "approved",
                                "reason_length": reason_length(&approval.preview),
                                "note_length": note_length,
                            })),
                        },
                    )
                    .await?;
                    Ok(true)
                })
                .await
                .map_err(db_error)?;
            if !claimed {
                return Err(conflict_error());
            }
            core.events.send(Event::ApprovalDecided {
                approval_id: params.approval_id.clone(),
                op_id: operation.op_id,
                status: ApprovalStatusDto::Approved,
                decided_by: Some(context.principal.to_string()),
            });

            let audit_context = audit_context_for(&operation);
            let result = core
                .operations
                .execute_approved(
                    &core.db,
                    &audit_context,
                    operation.op_id,
                    &plan,
                    &action,
                    &pre_kinds,
                    &core.execute_options(),
                    now,
                )
                .await;
            cleanup_payloads(core, &payload_descs).await;
            let result = result.map_err(write::operation_error)?;

            if result.status == OperationStatus::Succeeded {
                if let Some(root_id) = plan.root_id
                    && let Ok(root) = roots::find(core, root_id).await
                {
                    write::update_index(core, &root, &plan, &result).await;
                }
                if operation.kind == OperationKind::Undo
                    && let Some(original_id) = operation.undo_of
                {
                    let finish = core
                        .db
                        .write(async |conn| {
                            operations::transition(conn, original_id, OperationStatus::Undone, now)
                                .await?;
                            operations::set_undone_by(conn, original_id, operation.op_id).await?;
                            Ok::<(), nexus_db::DbError>(())
                        })
                        .await;
                    if let Err(error) = finish {
                        tracing::warn!(?error, "could not mark the original operation undone");
                    }
                }
            }
            let updated_approval = load_approval(core, &params.approval_id).await?;
            Ok(ApprovalsDecideResult {
                approval: approval_dto(updated_approval)?,
                operation: write::result_dto(result),
            })
        }
        ApprovalDecision::Reject => {
            let decided_by = context.principal.to_string();
            let payload_descs = stored_payloads(&operation.request);
            let rejected = core
                .db
                .write(async |conn| {
                    if !approval_repo::decide(
                        conn,
                        &params.approval_id,
                        ApprovalStatus::Rejected,
                        &decided_by,
                        now,
                    )
                    .await?
                    {
                        return Ok(false);
                    }
                    operations::transition(conn, operation.op_id, OperationStatus::Rejected, now)
                        .await?;
                    skip_pending_items(conn, operation.op_id).await?;
                    audit::insert(
                        conn,
                        &NewAuditEvent {
                            ts: now,
                            principal: context.principal.to_string(),
                            event_type: AuditEventType::ApprovalDecided,
                            op_id: Some(operation.op_id),
                            target: Some(params.approval_id.clone()),
                            details: Some(json!({
                                "approval_id": params.approval_id,
                                "decision": "reject",
                                "status": "rejected",
                                "reason_length": reason_length(&approval.preview),
                                "note_length": note_length,
                            })),
                        },
                    )
                    .await?;
                    Ok(true)
                })
                .await
                .map_err(db_error)?;
            if !rejected {
                return Err(conflict_error());
            }
            cleanup_payloads(core, &payload_descs).await;
            core.events.send(Event::ApprovalDecided {
                approval_id: params.approval_id.clone(),
                op_id: operation.op_id,
                status: ApprovalStatusDto::Rejected,
                decided_by: Some(context.principal.to_string()),
            });
            let updated_approval = load_approval(core, &params.approval_id).await?;
            let operation_dto = rejected_operation_dto(&operation, ApprovalStatusDto::Rejected);
            Ok(ApprovalsDecideResult {
                approval: approval_dto(updated_approval)?,
                operation: operation_dto,
            })
        }
    }
}

async fn load_approval(core: &Core, approval_id: &str) -> Result<Approval> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    approval_repo::get(&mut conn, approval_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found_error)
}

async fn load_decision_state(
    core: &Core,
    approval_id: &str,
) -> Result<(Approval, Operation, Vec<OperationItem>)> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    let approval = approval_repo::get(&mut conn, approval_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found_error)?;
    let operation = operations::get(&mut conn, approval.op_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| NexusError::new(ErrorCode::Internal, "The approval operation is missing"))?;
    let items = operations::items(&mut conn, approval.op_id)
        .await
        .map_err(db_error)?;
    Ok((approval, operation, items))
}

async fn skip_pending_items(
    conn: &mut nexus_db::SqliteConnection,
    op_id: OperationId,
) -> nexus_db::Result<()> {
    for item in operations::items(conn, op_id).await? {
        if item.status == ItemStatus::Pending {
            operations::finish_item(
                conn,
                item.item_id,
                &ItemCompletion {
                    status: ItemStatus::Skipped,
                    post_hash: None,
                    post_size: None,
                    post_mtime: None,
                    error_code: None,
                },
            )
            .await?;
        }
    }
    Ok(())
}

fn rejected_operation_dto(operation: &Operation, status: ApprovalStatusDto) -> OperationResultDto {
    OperationResultDto {
        op_id: operation.op_id,
        status: match status {
            ApprovalStatusDto::Rejected => OperationStatusDto::Rejected,
            ApprovalStatusDto::Expired => OperationStatusDto::Expired,
            ApprovalStatusDto::Approved => OperationStatusDto::Approved,
            ApprovalStatusDto::Pending => OperationStatusDto::PendingApproval,
        },
        summary: operation.summary.clone(),
        items: Vec::new(),
        approval_id: None,
        approval_required: None,
        error_code: None,
    }
}

fn audit_context_for(operation: &Operation) -> RequestContext {
    let principal = if operation.principal == "user:desktop" {
        Principal::UserDesktop
    } else if operation.principal == "user:cli" {
        Principal::UserCli
    } else if let Some(profile) = operation.principal.strip_prefix("agent:") {
        Principal::Agent(profile.to_owned())
    } else if operation.principal == "ai:workspace" {
        Principal::AiWorkspace
    } else {
        Principal::UserDesktop
    };
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("nexus-approval", "0.0.0"),
    )
}

fn stored_payloads(request: &Value) -> Vec<StoredPayload> {
    request
        .get("approval_payloads")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<StoredPayload>>(value).ok())
        .unwrap_or_default()
}

async fn cleanup_payloads(core: &Core, payloads: &[StoredPayload]) {
    for payload in payloads {
        if let StoredPayload::Staged { relative, .. } = payload {
            core.pending_payloads.remove(relative).await;
        }
    }
}

async fn reconstruct(
    core: &Core,
    operation: &Operation,
    items: &[OperationItem],
) -> Result<(
    OperationPlan,
    FileAction,
    Vec<Option<EntryKind>>,
    Vec<StoredPayload>,
)> {
    let meta_value = operation
        .request
        .get("planned_steps")
        .cloned()
        .ok_or_else(|| NexusError::new(ErrorCode::Internal, "The approval plan is missing"))?;
    let metas: Vec<StoredStepMeta> = serde_json::from_value(meta_value).map_err(|error| {
        tracing::error!(?error, "stored approval plan is invalid");
        NexusError::new(ErrorCode::Internal, "The approval plan is invalid")
    })?;
    let payload_descs = stored_payloads(&operation.request);
    if metas.len() != items.len() || payload_descs.len() != items.len() {
        return Err(NexusError::new(
            ErrorCode::Internal,
            "The approval plan does not match its steps",
        ));
    }
    let root_id = operation.root_id.ok_or_else(|| {
        NexusError::new(ErrorCode::Internal, "The approval operation has no root")
    })?;
    let root = roots::find(core, root_id).await?;
    let root_for_path = root.clone();
    let root_path = blocking(move || roots::current_path(&root_for_path)).await?;

    let mut plan = OperationPlan::new(
        operation.kind,
        operation.summary.clone(),
        operation.request.clone(),
    )
    .root(root_id);
    if let Some(undo_of) = operation.undo_of {
        plan = plan.undo_of(undo_of);
    }
    let mut payloads = Vec::with_capacity(items.len());
    let mut pre_kinds = Vec::with_capacity(items.len());
    for (item, meta) in items.iter().zip(&metas) {
        let mut step = PlannedStep::new(item.action);
        if let Some(src) = &item.src_path {
            step = step.source(src);
        }
        if let Some(dst) = &item.dst_path {
            step = step.target(dst);
        }
        if let Some(uid) = item.entry_uid {
            step = step.entry_uid(uid);
        }
        let expected = ExpectedState {
            hash: meta.expected_hash.clone(),
            size: meta.expected_size,
            mtime: meta.expected_mtime,
            kind: meta.expected_kind.map(StoredKind::to_entry),
        };
        if expected != ExpectedState::default() {
            step = step.expect(expected);
        }
        if meta.snapshot {
            step = step.with_snapshot();
        }
        if meta.replace {
            step = step.replace_target();
        }
        plan = plan.step(step);
        pre_kinds.push(meta.pre_kind.map(StoredKind::to_entry));
    }
    for desc in &payload_descs {
        payloads.push(match desc {
            StoredPayload::None => Payload::None,
            StoredPayload::Staged { relative, hash } => {
                let bytes = core
                    .pending_payloads
                    .load(relative, hash)
                    .await
                    .map_err(write::operation_error)?;
                Payload::Bytes(bytes)
            }
            StoredPayload::Snapshot { relative, hash } => Payload::Snapshot {
                base: core.snapshots.base().clone(),
                relative: relative.clone(),
                hash: hash.clone(),
            },
        });
    }
    let action = FileAction::new(root_path, payloads, core.snapshots.clone(), false);
    Ok((plan, action, pre_kinds, payload_descs))
}

/// Longest stored value of a client-claimed display field, in characters.
const MAX_CLAIMED_DISPLAY_CHARS: usize = 64;

/// Bounds the client-claimed display values before they are stored in an approval preview.
///
/// The values come unchecked from `session.hello` and are only shown; control characters are
/// removed so that a value stays on one line, and each field is cut to a fixed length so that an
/// agent cannot fill the database through its approvals.
fn bounded_display(display: &nexus_protocol::ClientDisplayDto) -> nexus_protocol::ClientDisplayDto {
    fn bound(text: &str) -> String {
        text.chars()
            .filter(|c| !c.is_control())
            .take(MAX_CLAIMED_DISPLAY_CHARS)
            .collect()
    }
    nexus_protocol::ClientDisplayDto {
        provider: bound(&display.provider),
        model: bound(&display.model),
        locality: bound(&display.locality),
    }
}

/// Permissions that an approved agent operation still needs (S6-08).
async fn required_approval_permissions(
    core: &Core,
    operation: &Operation,
) -> Result<Vec<Permission>> {
    Ok(match operation.kind {
        OperationKind::CreateFile | OperationKind::CreateDir => vec![Permission::Create],
        OperationKind::Edit | OperationKind::Write => vec![Permission::Modify],
        OperationKind::Rename | OperationKind::Move => vec![Permission::Move],
        OperationKind::Copy => vec![Permission::Read, Permission::Create],
        OperationKind::Delete => vec![Permission::Delete],
        OperationKind::Undo => {
            vec![crate::ops::undo::required_permission(core, operation).await?]
        }
    })
}

/// Whether the requesting agent profile and its grants still allow the operation.
async fn approval_permitted(core: &Core, operation: &Operation) -> Result<bool> {
    let Some(root_id) = operation.root_id else {
        return Ok(false);
    };
    let required = required_approval_permissions(core, operation).await?;
    permissions::principal_may_execute(core, &operation.principal, root_id, &required).await
}

/// Rejects open approvals whose profile was disabled or deleted or whose right was revoked (S6-08).
pub(crate) async fn reject_revoked_approvals(core: &Core, profile_id: &str) -> Result<()> {
    let principal = format!("agent:{profile_id}");
    let pending = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        approval_repo::pending(&mut conn).await.map_err(db_error)?
    };
    for approval in pending
        .into_iter()
        .filter(|approval| approval.requested_by == principal)
    {
        let operation = {
            let mut conn = core.db.read().await.map_err(db_error)?;
            operations::get(&mut conn, approval.op_id)
                .await
                .map_err(db_error)?
        };
        let Some(operation) = operation else {
            continue;
        };
        if approval_permitted(core, &operation).await? {
            continue;
        }
        let now = core.clock.now_ms();
        let payloads = stored_payloads(&operation.request);
        let rejected = core
            .db
            .write(async |conn| {
                if !approval_repo::revoke(conn, &approval.approval_id, now).await? {
                    return Ok(false);
                }
                operations::transition(conn, approval.op_id, OperationStatus::Rejected, now)
                    .await?;
                skip_pending_items(conn, approval.op_id).await?;
                audit::insert(
                    conn,
                    &NewAuditEvent {
                        ts: now,
                        principal: "system:permission".to_owned(),
                        event_type: AuditEventType::ApprovalDecided,
                        op_id: Some(approval.op_id),
                        target: Some(approval.approval_id.clone()),
                        details: Some(json!({
                            "approval_id": approval.approval_id,
                            "decision": "revoke",
                            "status": "rejected",
                            "reason": "revoked",
                            "reason_length": reason_length(&approval.preview),
                        })),
                    },
                )
                .await?;
                Ok(true)
            })
            .await
            .map_err(db_error)?;
        if !rejected {
            continue;
        }
        cleanup_payloads(core, &payloads).await;
        core.events.send(Event::ApprovalDecided {
            approval_id: approval.approval_id,
            op_id: approval.op_id,
            status: ApprovalStatusDto::Rejected,
            decided_by: None,
        });
    }
    Ok(())
}

async fn expire_overdue_parts(
    db: &Db,
    now: i64,
    pending: &PendingStore,
) -> Result<Vec<(String, OperationId, Vec<StoredPayload>)>> {
    let due = {
        let mut conn = db.read().await.map_err(db_error)?;
        approval_repo::due_for_expiry(&mut conn, now)
            .await
            .map_err(db_error)?
    };
    if due.is_empty() {
        return Ok(Vec::new());
    }
    let expired = db
        .write(async |conn| {
            let mut changed = Vec::new();
            for approval in due {
                if !approval_repo::expire(conn, &approval.approval_id, now).await? {
                    continue;
                }
                let Some(operation) = operations::get(conn, approval.op_id).await? else {
                    continue;
                };
                if operation.status == OperationStatus::PendingApproval {
                    operations::transition(conn, approval.op_id, OperationStatus::Expired, now)
                        .await?;
                    skip_pending_items(conn, approval.op_id).await?;
                }
                audit::insert(
                    conn,
                    &NewAuditEvent {
                        ts: now,
                        principal: "system:approval".to_owned(),
                        event_type: AuditEventType::ApprovalDecided,
                        op_id: Some(approval.op_id),
                        target: Some(approval.approval_id.clone()),
                        details: Some(json!({
                            "approval_id": approval.approval_id,
                            "decision": "expire",
                            "status": "expired",
                            "reason_length": reason_length(&approval.preview),
                        })),
                    },
                )
                .await?;
                changed.push((
                    approval.approval_id,
                    approval.op_id,
                    stored_payloads(&operation.request),
                ));
            }
            Ok::<_, nexus_db::DbError>(changed)
        })
        .await
        .map_err(db_error)?;
    for (_, _, payloads) in &expired {
        for payload in payloads {
            if let StoredPayload::Staged { relative, .. } = payload {
                pending.remove(relative).await;
            }
        }
    }
    Ok(expired)
}

/// Expires all due approvals and emits `approval.decided` for each.
pub(crate) async fn expire_overdue(core: &Core) -> Result<()> {
    let now = core.clock.now_ms();
    let expired = expire_overdue_parts(&core.db, now, &core.pending_payloads).await?;
    for (approval_id, op_id, _) in expired {
        core.events.send(Event::ApprovalDecided {
            approval_id,
            op_id,
            status: ApprovalStatusDto::Expired,
            decided_by: None,
        });
    }
    Ok(())
}

async fn expire_overdue_parts_logged(db: &Db, now: i64, pending: &PendingStore, events: &EventBus) {
    match expire_overdue_parts(db, now, pending).await {
        Ok(expired) => {
            for (approval_id, op_id, _) in expired {
                events.send(Event::ApprovalDecided {
                    approval_id,
                    op_id,
                    status: ApprovalStatusDto::Expired,
                    decided_by: None,
                });
            }
        }
        Err(error) => tracing::warn!(?error, "approval expiry check failed"),
    }
}

/// Spawns the minute check that expires due approvals (S6-05).
pub(crate) fn spawn_expiry_task(
    db: Db,
    clock: Arc<dyn Clock>,
    pending: PendingStore,
    events: EventBus,
    interval: Duration,
) -> tokio::task::AbortHandle {
    let handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        loop {
            ticker.tick().await;
            expire_overdue_parts_logged(&db, clock.now_ms(), &pending, &events).await;
        }
    });
    handle.abort_handle()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_shows_removed_and_added_lines() {
        let diff = unified_diff("a.txt", "alpha\nbeta\n", "alpha\nomega\n");
        assert!(!diff.truncated);
        assert!(diff.text.contains("-beta\n"), "{}", diff.text);
        assert!(diff.text.contains("+omega\n"), "{}", diff.text);
        assert_eq!((diff.added_lines, diff.removed_lines), (1, 1));
    }

    #[test]
    fn diff_is_capped_with_a_note() {
        let old = "a\n".repeat(60_000);
        let new = "b\n".repeat(60_000);
        let diff = unified_diff("big.txt", &old, &new);
        assert!(diff.truncated);
        assert!(diff.text.len() <= DIFF_LIMIT_BYTES);
        assert!(diff.text.contains("diff truncated at 64 KiB"));
    }

    #[test]
    fn reasons_are_validated() {
        assert!(validate_reason(Some(&"x".repeat(500))).is_ok());
        assert!(validate_reason(Some(&"x".repeat(501))).is_err());
        assert_eq!(validate_reason(None).unwrap(), None);
    }
}
