//! Crash recovery through the real core (S5-07): REC-01 to REC-04.
//!
//! Every test lets the core stop at a defined point, starts a new core on the same data folder and
//! checks the recorded state, the file on disk and the recovery report of `system.status`.
//!
//! The whole file needs the `fault-injection` feature:
//! `cargo test -p nexus-core --features fault-injection`.

#![cfg(feature = "fault-injection")]
#![allow(clippy::unwrap_used)]

use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

use nexus_core::{ClientInfo, Core, CoreConfig, Fault, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::audit::{self, AuditEventType};
use nexus_db::repo::operations::{self, ItemStatus, OperationStatus};
use nexus_protocol::{
    ApprovalDecision, ApprovalsDecideParams, ApprovalsListParams, ConflictPolicy, ErrorCode,
    FilesCopyParams, FilesEditParams, GrantsSetParams, OperationStatusDto, PathRef,
    ProfilesCreateParams, Request, Response, RootId, RootsAddParams, StatusInfo, TextEdit,
};
use tempfile::TempDir;

fn user() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("recovery-test", "0.0.0"),
    )
}

fn agent(profile: &str) -> RequestContext {
    RequestContext::new(
        Principal::Agent(profile.to_owned()),
        SessionId::new(),
        ClientInfo::new("recovery-test", "0.0.0"),
    )
}

async fn start(temp: &TempDir) -> Core {
    Core::start(
        CoreConfig::new("0.1.0-test", temp.path().join("data")),
        nexus_core::memory_store(),
    )
    .await
    .unwrap()
}

async fn add_root(core: &Core, folder: &Path) -> RootId {
    let response = core
        .handle(
            &user(),
            Request::RootsAdd(RootsAddParams {
                path: folder.to_str().unwrap().to_owned(),
                display_name: None,
            }),
        )
        .await
        .unwrap();
    let Response::RootsAdd(root) = response else {
        panic!("wrong response: {response:?}");
    };
    root.root_id
}

async fn status(core: &Core) -> StatusInfo {
    let response = core
        .handle(
            &user(),
            Request::SystemStatus(nexus_protocol::SystemStatusParams {}),
        )
        .await
        .unwrap();
    let Response::SystemStatus(status) = response else {
        panic!("wrong response: {response:?}");
    };
    status
}

async fn hash_of(core: &Core, root_id: RootId, rel_path: &str) -> String {
    let response = core
        .handle(
            &user(),
            Request::FilesGetMetadata(nexus_protocol::FilesGetMetadataParams {
                target: PathRef::Root {
                    root_id,
                    rel_path: rel_path.to_owned(),
                },
                include_hash: true,
            }),
        )
        .await
        .unwrap();
    let Response::FilesGetMetadata(metadata) = response else {
        panic!("wrong response: {response:?}");
    };
    metadata.content_hash.unwrap()
}

async fn edit(
    core: &Core,
    root_id: RootId,
    rel_path: &str,
    expected_hash: String,
) -> Result<(), ErrorCode> {
    let result = core
        .handle(
            &user(),
            Request::FilesEdit(FilesEditParams {
                reason: None,
                target: PathRef::Root {
                    root_id,
                    rel_path: rel_path.to_owned(),
                },
                expected_hash,
                edits: vec![TextEdit {
                    old_text: "alpha".to_owned(),
                    new_text: "omega".to_owned(),
                }],
                replace_all: None,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await;
    result.map(|_| ()).map_err(|error| error.code)
}

fn database_path(temp: &TempDir) -> std::path::PathBuf {
    temp.path().join(r"data\database\nexus.db")
}

async fn inspect(temp: &TempDir) -> (OperationStatus, ItemStatus, Option<String>) {
    let db = Db::open(database_path(temp)).await.unwrap();
    let (status, item_status, error_code) = {
        let mut conn = db.read().await.unwrap();
        let operations =
            operations::list(&mut conn, &operations::OperationFilter::default(), None, 10)
                .await
                .unwrap();
        let operation = operations.first().expect("an operation");
        let items = operations::items(&mut conn, operation.op_id).await.unwrap();
        let item = items.first().expect("an item");
        (operation.status, item.status, item.error_code.clone())
    };
    db.close().await;
    (status, item_status, error_code)
}

async fn recovery_audit_events(temp: &TempDir) -> usize {
    let db = Db::open(database_path(temp)).await.unwrap();
    let events = {
        let mut conn = db.read().await.unwrap();
        audit::list(&mut conn, None, 50).await.unwrap()
    };
    db.close().await;
    events
        .iter()
        .filter(|event| event.event.event_type == AuditEventType::Recovery)
        .count()
}

/// Sets the modification time of the one temp file in `folder` two hours into the past.
fn age_temp_file(folder: &Path) {
    let entry = fs::read_dir(folder)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().contains(".nexus-tmp-"))
        .expect("a left-over temp file");
    let file = OpenOptions::new().write(true).open(entry.path()).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(2 * 60 * 60))
        .unwrap();
}

fn temp_files(folder: &Path) -> usize {
    fs::read_dir(folder)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".nexus-tmp-"))
        .count()
}

async fn setup() -> (TempDir, std::path::PathBuf, Core, RootId) {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("root");
    fs::create_dir_all(folder.join("docs")).unwrap();
    fs::write(folder.join(r"docs\a.txt"), "alpha").unwrap();
    let core = start(&temp).await;
    let root_id = add_root(&core, &folder).await;
    (temp, folder, core, root_id)
}

#[tokio::test]
async fn rec_01_a_crash_after_pending_leaves_the_file_unchanged() {
    let (temp, folder, core, root_id) = setup().await;
    let hash = hash_of(&core, root_id, r"docs\a.txt").await;
    core.inject_fault(Fault::AfterPending);
    assert_eq!(
        edit(&core, root_id, r"docs\a.txt", hash).await,
        Err(ErrorCode::Internal)
    );
    core.shutdown().await;
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");

    let core = start(&temp).await;
    let report = status(&core).await.recovery.expect("a recovery notice");
    assert_eq!(report.operations, 1);
    assert_eq!(report.items_done, 0);
    assert_eq!(report.items_failed, 1);
    core.shutdown().await;

    assert_eq!(
        inspect(&temp).await,
        (
            OperationStatus::Failed,
            ItemStatus::Failed,
            Some("RECOVERY_NOT_EXECUTED".to_owned())
        )
    );
    assert!(recovery_audit_events(&temp).await >= 1);
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");
}

#[tokio::test]
async fn rec_05_steps_that_never_started_do_not_count_as_succeeded() {
    let (temp, folder, core, root_id) = setup().await;
    fs::write(folder.join(r"docs\b.txt"), "beta").unwrap();
    fs::create_dir_all(folder.join("dest")).unwrap();
    let path = |rel_path: &str| PathRef::Root {
        root_id,
        rel_path: rel_path.to_owned(),
    };
    // The crash hits after the first of two copies; the second step is never even recorded.
    core.inject_fault(Fault::BeforeDone);
    let result = core
        .handle(
            &user(),
            Request::FilesCopy(FilesCopyParams {
                reason: None,
                targets: vec![path(r"docs\a.txt"), path(r"docs\b.txt")],
                target_dir: path("dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await;
    assert_eq!(
        result.map(|_| ()).map_err(|error| error.code),
        Err(ErrorCode::Internal)
    );
    core.shutdown().await;
    assert!(folder.join(r"dest\a.txt").exists());
    assert!(!folder.join(r"dest\b.txt").exists());

    let core = start(&temp).await;
    let report = status(&core).await.recovery.expect("a recovery notice");
    assert_eq!(report.operations, 1);
    assert_eq!(report.items_done, 1);
    assert_eq!(report.items_failed, 1);
    core.shutdown().await;

    let (status, item_status, _) = inspect(&temp).await;
    assert_eq!(status, OperationStatus::PartiallyFailed);
    assert_eq!(item_status, ItemStatus::Done);
}

#[tokio::test]
async fn rec_02_a_crash_after_the_action_is_recognised_as_done() {
    let (temp, folder, core, root_id) = setup().await;
    let hash = hash_of(&core, root_id, r"docs\a.txt").await;
    core.inject_fault(Fault::BeforeDone);
    assert_eq!(
        edit(&core, root_id, r"docs\a.txt", hash).await,
        Err(ErrorCode::Internal)
    );
    core.shutdown().await;
    // The action ran before the crash; only the `done` transition is missing.
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"omega");

    let core = start(&temp).await;
    let report = status(&core).await.recovery.expect("a recovery notice");
    assert_eq!(report.operations, 1);
    assert_eq!(report.items_done, 1);
    assert_eq!(report.items_failed, 0);
    core.shutdown().await;

    assert_eq!(
        inspect(&temp).await,
        (OperationStatus::Succeeded, ItemStatus::Done, None)
    );
    assert!(recovery_audit_events(&temp).await >= 1);
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"omega");
}

#[tokio::test]
async fn rec_03_a_crash_inside_write_atomic_keeps_the_original_and_cleans_the_temp_file() {
    let (temp, folder, core, root_id) = setup().await;
    let hash = hash_of(&core, root_id, r"docs\a.txt").await;
    core.inject_fault(Fault::InWriteAtomic);
    assert_eq!(
        edit(&core, root_id, r"docs\a.txt", hash).await,
        Err(ErrorCode::Internal)
    );
    core.shutdown().await;
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");
    assert_eq!(temp_files(&folder.join("docs")), 1);
    // The cleanup removes only temp files older than one hour; age the file for the test.
    age_temp_file(&folder.join("docs"));

    let core = start(&temp).await;
    let report = status(&core).await.recovery.expect("a recovery notice");
    assert_eq!(report.temp_files_removed, 1);
    assert_eq!(report.items_failed, 1);
    core.shutdown().await;

    assert_eq!(temp_files(&folder.join("docs")), 0);
    assert_eq!(
        inspect(&temp).await,
        (
            OperationStatus::Failed,
            ItemStatus::Failed,
            Some("RECOVERY_NOT_EXECUTED".to_owned())
        )
    );
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");
}

#[tokio::test]
async fn rec_04_a_damaged_database_is_replaced_by_the_newest_valid_backup() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("root");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("keep.txt"), "keep").unwrap();
    let core = start(&temp).await;
    let _root_id = add_root(&core, &folder).await;
    core.shutdown().await;

    // The first start already wrote today's copy. Make sure one exists and is valid.
    let db = Db::open(database_path(&temp)).await.unwrap();
    let backup = db
        .daily_backup(temp.path().join("data").join("backups"), nexus_core_now())
        .await
        .unwrap();
    db.close().await;
    if backup.is_none() {
        let backups = temp.path().join("data").join("backups");
        assert!(fs::read_dir(backups).unwrap().next().is_some());
    }

    // Damage the header; SQLite reports `file is not a database` or a failed quick check.
    let mut file = OpenOptions::new()
        .write(true)
        .open(database_path(&temp))
        .unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(&[0_u8; 4096]).unwrap();
    drop(file);

    let core = start(&temp).await;
    let report = status(&core).await.recovery.expect("a recovery notice");
    assert!(report.database_restored, "{report:?}");
    core.shutdown().await;

    let corrupt = fs::read_dir(temp.path().join(r"data\database"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".corrupt-"))
        .count();
    assert_eq!(corrupt, 1);
    assert!(recovery_audit_events(&temp).await >= 1);
    // The restored copy is a usable database.
    let db = Db::open(database_path(&temp)).await.unwrap();
    db.quick_check().await.unwrap();
    db.close().await;
}

async fn create_writer(core: &Core, root_id: RootId) {
    core.handle(
        &user(),
        Request::ProfilesCreate(ProfilesCreateParams {
            profile_id: "writer".to_owned(),
            display_name: "Writer".to_owned(),
            enabled: None,
            rate_limit_per_min: None,
            max_read_bytes: None,
        }),
    )
    .await
    .unwrap();
    core.handle(
        &user(),
        Request::GrantsSet(GrantsSetParams {
            profile_id: "writer".to_owned(),
            root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }),
    )
    .await
    .unwrap();
}

async fn request_pending_edit(core: &Core, root_id: RootId) -> nexus_protocol::OperationResultDto {
    let hash = hash_of(core, root_id, r"docs\a.txt").await;
    let response = core
        .handle(
            &agent("writer"),
            Request::FilesEdit(FilesEditParams {
                target: PathRef::Root {
                    root_id,
                    rel_path: r"docs\a.txt".to_owned(),
                },
                reason: Some("Change alpha to omega".to_owned()),
                expected_hash: hash,
                edits: vec![TextEdit {
                    old_text: "alpha".to_owned(),
                    new_text: "omega".to_owned(),
                }],
                replace_all: None,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let Response::FilesEdit(result) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(result.status, OperationStatusDto::PendingApproval);
    result
}

#[tokio::test]
async fn rec_06_pending_approval_survives_restart_and_stays_decidable() {
    let (temp, folder, core, root_id) = setup().await;
    create_writer(&core, root_id).await;
    let pending = request_pending_edit(&core, root_id).await;
    let approval_id = pending.approval_id.clone().expect("approval id");
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");
    core.shutdown().await;

    let core = start(&temp).await;
    let status = status(&core).await;
    assert!(
        status.recovery.is_none(),
        "pending_approval is not recovered"
    );
    let Response::ApprovalsList(list) = core
        .handle(&user(), Request::ApprovalsList(ApprovalsListParams {}))
        .await
        .unwrap()
    else {
        panic!("wrong approvals response");
    };
    assert_eq!(list.approvals.len(), 1);
    assert_eq!(list.approvals[0].approval_id, approval_id);
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");
    assert_eq!(
        inspect(&temp).await,
        (OperationStatus::PendingApproval, ItemStatus::Pending, None)
    );

    core.handle(
        &user(),
        Request::ApprovalsDecide(ApprovalsDecideParams {
            approval_id,
            decision: ApprovalDecision::Approve,
            note: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"omega");
    core.shutdown().await;
}

#[tokio::test]
async fn rec_07_an_approved_operation_crashing_after_pending_recovers_as_not_executed() {
    let (temp, folder, core, root_id) = setup().await;
    create_writer(&core, root_id).await;
    let pending = request_pending_edit(&core, root_id).await;
    let approval_id = pending.approval_id.clone().expect("approval id");
    core.inject_fault(Fault::AfterPending);
    let result = core
        .handle(
            &user(),
            Request::ApprovalsDecide(ApprovalsDecideParams {
                approval_id,
                decision: ApprovalDecision::Approve,
                note: None,
            }),
        )
        .await;
    assert_eq!(
        result.map(|_| ()).map_err(|error| error.code),
        Err(ErrorCode::Internal)
    );
    core.shutdown().await;
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");

    let core = start(&temp).await;
    let report = status(&core).await.recovery.expect("a recovery notice");
    assert_eq!(report.items_failed, 1);
    core.shutdown().await;
    assert_eq!(
        inspect(&temp).await,
        (
            OperationStatus::Failed,
            ItemStatus::Failed,
            Some("RECOVERY_NOT_EXECUTED".to_owned())
        )
    );
    assert_eq!(fs::read(folder.join(r"docs\a.txt")).unwrap(), b"alpha");
}

fn nexus_core_now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .try_into()
        .unwrap()
}
