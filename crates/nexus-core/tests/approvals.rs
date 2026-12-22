//! Approval workflow for agent writes (S6-05): modes, decisions, expiry, restart, risk,
//! cross-root permissions, events and agent undo.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nexus_core::{
    ClientInfo, Clock, Core, CoreConfig, Principal, RequestContext, SessionId, TestClock,
};
use nexus_db::Db;
use nexus_db::repo::approvals::{self, ApprovalStatus};
use nexus_db::repo::audit::{self, AuditEvent, AuditEventType};
use nexus_db::repo::operations::{self, OperationStatus};
use nexus_db::repo::snapshots;
use nexus_protocol::{
    AgentProfileDto, ApprovalDecision, ApprovalDto, ApprovalRiskDto, ApprovalStatusDto,
    ApprovalsDecideParams, ApprovalsDecideResult, ApprovalsListParams, ApprovalsListResult,
    ConflictPolicy, CreateKind, ErrorCode, Event, FilesCopyParams, FilesCreateParams,
    FilesDeleteParams, FilesEditParams, FilesGetMetadataParams, FilesMoveParams, FilesRenameParams,
    GrantModeDto, GrantsSetParams, NexusError, OperationResultDto, OperationStatusDto,
    OpsGetParams, OpsUndoParams, PathRef, PermissionDto, ProfilesCreateParams,
    ProfilesDeleteParams, ProfilesUpdateParams, Request, Response, RootId, RootsAddParams,
    SystemStatusParams, TextEdit,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    db: Db,
    root_id: RootId,
    folder: PathBuf,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        Self::build(None).await
    }

    async fn new_with_clock(clock: Arc<TestClock>) -> Self {
        Self::build(Some(clock)).await
    }

    async fn build(clock: Option<Arc<TestClock>>) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir_all(folder.join("docs")).unwrap();
        fs::create_dir_all(folder.join("source")).unwrap();
        fs::create_dir_all(folder.join("dest")).unwrap();
        fs::write(folder.join("notes.txt"), "0123456789abcdef").unwrap();
        fs::write(folder.join(r"docs\a.txt"), "alpha\nbeta\n").unwrap();
        fs::write(folder.join(r"source\one.txt"), "one").unwrap();
        fs::write(folder.join(r"source\two.txt"), "two").unwrap();

        let config = CoreConfig::new("0.1.0-test", temp.path().join("data"));
        let core = match &clock {
            Some(clock) => Core::start_with_clock(
                config,
                nexus_core::memory_store(),
                clock.clone(),
                Duration::from_millis(20),
            )
            .await
            .unwrap(),
            None => Core::start(config, nexus_core::memory_store())
                .await
                .unwrap(),
        };
        let response = core
            .handle(&user(), add_root_request(&folder))
            .await
            .unwrap();
        let Response::RootsAdd(root) = response else {
            panic!("wrong response: {response:?}");
        };
        let db = Db::open(temp.path().join(r"data\database\nexus.db"))
            .await
            .unwrap();
        let setup = Self {
            core,
            db,
            root_id: root.root_id,
            folder,
            temp,
        };
        setup.wait_for_index(4).await;
        setup
    }

    async fn wait_for_index(&self, files: u64) {
        for _ in 0..2_400 {
            let response = self
                .core
                .handle(&user(), Request::SystemStatus(SystemStatusParams {}))
                .await;
            if let Ok(Response::SystemStatus(status)) = response
                && let Some(index) = status.index
                && !index.scanning
                && index.files >= files
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the index did not become ready");
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.db.close().await;
        self.temp.close().unwrap();
    }

    fn target(&self, rel_path: &str) -> PathRef {
        PathRef::Root {
            root_id: self.root_id,
            rel_path: rel_path.to_owned(),
        }
    }

    fn target_on(&self, root_id: RootId, rel_path: &str) -> PathRef {
        PathRef::Root {
            root_id,
            rel_path: rel_path.to_owned(),
        }
    }

    async fn add_root(&self, name: &str, dirs: &[&str], files: &[(&str, &str)]) -> RootId {
        let folder = self.temp.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        for dir in dirs {
            fs::create_dir_all(folder.join(dir)).unwrap();
        }
        for (path, content) in files {
            fs::write(folder.join(path), content).unwrap();
        }
        let response = self
            .core
            .handle(&user(), add_root_request(&folder))
            .await
            .unwrap();
        let Response::RootsAdd(root) = response else {
            panic!("wrong response: {response:?}");
        };
        root.root_id
    }

    async fn user(&self, request: Request) -> Result<Response, NexusError> {
        self.core.handle(&user(), request).await
    }

    async fn create_profile(&self, profile_id: &str) -> AgentProfileDto {
        let response = self
            .user(Request::ProfilesCreate(ProfilesCreateParams {
                profile_id: profile_id.to_owned(),
                display_name: "Test agent".to_owned(),
                enabled: None,
                rate_limit_per_min: None,
                max_read_bytes: None,
            }))
            .await
            .unwrap();
        let Response::ProfilesCreate(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result.profile
    }

    async fn assign_root(&self, profile_id: &str, root_id: RootId) {
        self.user(Request::GrantsSet(GrantsSetParams {
            profile_id: profile_id.to_owned(),
            root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }))
        .await
        .unwrap();
    }

    async fn set_grant(
        &self,
        profile_id: &str,
        root_id: RootId,
        permission: PermissionDto,
        mode: Option<GrantModeDto>,
    ) {
        self.user(Request::GrantsSet(GrantsSetParams {
            profile_id: profile_id.to_owned(),
            root_id,
            assign_root: false,
            permission: Some(permission),
            mode,
        }))
        .await
        .unwrap();
    }

    async fn allow_all(&self, profile_id: &str, root_id: RootId) {
        self.assign_root(profile_id, root_id).await;
        for permission in [
            PermissionDto::FilesystemCreate,
            PermissionDto::FilesystemModify,
            PermissionDto::FilesystemMove,
        ] {
            self.set_grant(profile_id, root_id, permission, Some(GrantModeDto::Allow))
                .await;
        }
    }

    async fn hash_of(&self, rel_path: &str) -> String {
        let response = self
            .user(Request::FilesGetMetadata(FilesGetMetadataParams {
                target: self.target(rel_path),
                include_hash: true,
            }))
            .await
            .unwrap();
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response: {response:?}");
        };
        metadata.content_hash.unwrap()
    }

    async fn approvals(&self) -> Vec<ApprovalDto> {
        let response = self
            .user(Request::ApprovalsList(ApprovalsListParams {}))
            .await
            .unwrap();
        let Response::ApprovalsList(ApprovalsListResult { approvals }) = response else {
            panic!("wrong response: {response:?}");
        };
        approvals
    }

    async fn decide(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
    ) -> Result<ApprovalsDecideResult, NexusError> {
        let response = self
            .user(Request::ApprovalsDecide(ApprovalsDecideParams {
                approval_id: approval_id.to_owned(),
                decision,
                note: None,
            }))
            .await?;
        let Response::ApprovalsDecide(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(*result)
    }

    async fn approve(&self, approval_id: &str) -> ApprovalsDecideResult {
        self.decide(approval_id, ApprovalDecision::Approve)
            .await
            .unwrap()
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("approvals-test", "0.0.0"),
    )
}

fn user() -> RequestContext {
    context(Principal::UserDesktop)
}

fn cli() -> RequestContext {
    context(Principal::UserCli)
}

fn agent(profile: &str) -> RequestContext {
    context(Principal::Agent(profile.to_owned()))
}

fn add_root_request(folder: &Path) -> Request {
    Request::RootsAdd(RootsAddParams {
        path: folder.to_str().unwrap().to_owned(),
        display_name: None,
    })
}

fn file_result(response: Response) -> OperationResultDto {
    match response {
        Response::FilesCreate(result)
        | Response::FilesEdit(result)
        | Response::FilesRename(result)
        | Response::FilesMove(result)
        | Response::FilesCopy(result)
        | Response::FilesDelete(result) => result,
        other => panic!("wrong response: {other:?}"),
    }
}

fn edit_params(target: PathRef, hash: String, reason: Option<&str>) -> FilesEditParams {
    FilesEditParams {
        target,
        reason: reason.map(str::to_owned),
        expected_hash: hash,
        edits: vec![TextEdit {
            old_text: "beta".to_owned(),
            new_text: "gamma".to_owned(),
        }],
        replace_all: None,
        confirm_no_snapshot: false,
        dry_run: false,
    }
}

fn pending_approval(result: &OperationResultDto) -> String {
    assert_eq!(result.status, OperationStatusDto::PendingApproval);
    result.approval_id.clone().expect("an approval id")
}

async fn test_events(
    events: &mut tokio::sync::broadcast::Receiver<Event>,
    want_created: bool,
) -> Event {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let event = tokio::time::timeout(remaining, events.recv())
            .await
            .expect("event timeout")
            .expect("event channel");
        let is_created = matches!(event, Event::ApprovalCreated { .. });
        let is_decided = matches!(event, Event::ApprovalDecided { .. });
        if (want_created && is_created) || (!want_created && is_decided) {
            return event;
        }
    }
}

#[tokio::test]
async fn approval_required_works_for_every_write_method() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let ctx = agent("writer");

    // create
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("new.txt"),
                reason: Some("Create the greeting".to_owned()),
                kind: CreateKind::File,
                content: Some("hello".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    assert!(!setup.folder.join("new.txt").exists());
    let list = setup.approvals().await;
    let approval = list
        .iter()
        .find(|item| item.approval_id == approval_id)
        .expect("approval listed");
    assert_eq!(approval.risk, ApprovalRiskDto::Low);
    assert_eq!(approval.requested_by, "agent:writer");
    let reason = approval.preview.reason.as_ref().expect("reason");
    assert!(reason.untrusted);
    assert_eq!(reason.length, 19);
    assert_eq!(
        approval.preview.paths[0].path.rsplit('\\').next(),
        Some("new.txt")
    );
    // Agent dry run reports the approval requirement.
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("preview.txt"),
                reason: None,
                kind: CreateKind::File,
                content: Some("x".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: true,
            }),
        )
        .await
        .unwrap();
    assert_eq!(file_result(response).approval_required, Some(true));
    assert!(!setup.folder.join("preview.txt").exists());

    let approved = setup.approve(&approval_id).await;
    assert_eq!(approved.approval.status, ApprovalStatusDto::Approved);
    assert_eq!(approved.operation.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join("new.txt")).unwrap(),
        "hello"
    );
    assert!(setup.approvals().await.is_empty());

    // edit
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(edit_params(
                setup.target(r"docs\a.txt"),
                hash,
                Some("Fix the wording"),
            )),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\nbeta\n"
    );
    let approval = setup
        .approvals()
        .await
        .into_iter()
        .find(|item| item.approval_id == approval_id)
        .unwrap();
    assert_eq!(approval.risk, ApprovalRiskDto::Medium);
    let diff = approval.preview.diff.as_ref().expect("diff");
    assert!(diff.text.contains("-beta\n"), "{}", diff.text);
    assert!(diff.text.contains("+gamma\n"), "{}", diff.text);
    assert_eq!(approval.preview.stats.added_lines, 1);
    assert_eq!(approval.preview.stats.removed_lines, 1);
    let approved = setup.approve(&approval_id).await;
    assert_eq!(approved.operation.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\ngamma\n"
    );
    let Response::OpsGet(detail) = setup
        .core
        .handle(
            &ctx,
            Request::OpsGet(OpsGetParams {
                op_id: result.op_id,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(
        detail.operation.operation.status,
        OperationStatusDto::Succeeded
    );

    // rename
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesRename(FilesRenameParams {
                target: setup.target(r"source\one.txt"),
                reason: None,
                new_name: "one-renamed.txt".to_owned(),
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let approval_id = pending_approval(&file_result(response));
    assert!(setup.folder.join(r"source\one.txt").exists());
    setup.approve(&approval_id).await;
    assert!(!setup.folder.join(r"source\one.txt").exists());
    assert!(setup.folder.join(r"source\one-renamed.txt").exists());

    // move
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesMove(FilesMoveParams {
                targets: vec![setup.target(r"source\one-renamed.txt")],
                reason: None,
                target_dir: setup.target("dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let approval_id = pending_approval(&file_result(response));
    assert!(setup.folder.join(r"source\one-renamed.txt").exists());
    assert!(!setup.folder.join(r"dest\one-renamed.txt").exists());
    setup.approve(&approval_id).await;
    assert!(setup.folder.join(r"dest\one-renamed.txt").exists());

    // copy
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesCopy(FilesCopyParams {
                targets: vec![setup.target(r"dest\one-renamed.txt")],
                reason: None,
                target_dir: setup.target(""),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let approval_id = pending_approval(&file_result(response));
    assert!(!setup.folder.join("one-renamed.txt").exists());
    setup.approve(&approval_id).await;
    assert_eq!(
        fs::read_to_string(setup.folder.join("one-renamed.txt")).unwrap(),
        "one"
    );
    assert!(setup.approvals().await.is_empty());
    setup.close().await;
}

#[tokio::test]
async fn allow_mode_executes_directly_and_keeps_delete_denied() {
    let setup = Setup::new().await;
    setup.create_profile("fast-agent").await;
    setup.assign_root("fast-agent", setup.root_id).await;
    let ctx = agent("fast-agent");

    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("dry-ask.txt"),
                reason: None,
                kind: CreateKind::File,
                content: Some("x".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: true,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert_eq!(result.approval_required, Some(true));
    assert!(!setup.folder.join("dry-ask.txt").exists());
    assert!(setup.approvals().await.is_empty());

    setup
        .set_grant(
            "fast-agent",
            setup.root_id,
            PermissionDto::FilesystemCreate,
            Some(GrantModeDto::Allow),
        )
        .await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("dry-allow.txt"),
                reason: None,
                kind: CreateKind::File,
                content: Some("x".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: true,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert_eq!(result.approval_required, Some(false));
    assert!(!setup.folder.join("dry-allow.txt").exists());

    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("allowed.txt"),
                reason: None,
                kind: CreateKind::File,
                content: Some("allowed".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(result.approval_id.is_none());
    assert_eq!(
        fs::read_to_string(setup.folder.join("allowed.txt")).unwrap(),
        "allowed"
    );

    let error = setup
        .core
        .handle(
            &ctx,
            Request::FilesDelete(FilesDeleteParams {
                targets: vec![setup.target("allowed.txt")],
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(setup.folder.join("allowed.txt").exists());
    setup.close().await;
}

#[tokio::test]
async fn changed_file_is_a_conflict_and_keeps_the_new_content() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let ctx = agent("writer");
    let hash = setup.hash_of("notes.txt").await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(FilesEditParams {
                target: setup.target("notes.txt"),
                reason: Some("Change the token".to_owned()),
                expected_hash: hash,
                edits: Vec::new(),
                replace_all: Some("new content from the agent".to_owned()),
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    assert_eq!(
        fs::read_to_string(setup.folder.join("notes.txt")).unwrap(),
        "0123456789abcdef"
    );

    fs::write(setup.folder.join("notes.txt"), "changed outside").unwrap();
    let decided = setup.approve(&approval_id).await;
    assert_eq!(decided.approval.status, ApprovalStatusDto::Approved);
    assert_eq!(decided.operation.status, OperationStatusDto::Failed);
    assert_eq!(decided.operation.error_code.as_deref(), Some("CONFLICT"));
    assert_eq!(
        decided.operation.items[0].error_code.as_deref(),
        Some("CONFLICT")
    );
    assert_eq!(
        fs::read_to_string(setup.folder.join("notes.txt")).unwrap(),
        "changed outside"
    );
    let Response::OpsGet(detail) = setup
        .user(Request::OpsGet(OpsGetParams {
            op_id: result.op_id,
        }))
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(
        detail.operation.operation.status,
        OperationStatusDto::Failed
    );
    assert_eq!(
        detail.operation.operation.error_code.as_deref(),
        Some("CONFLICT")
    );
    let snapshots_count: i64 = {
        let mut conn = setup.db.read().await.unwrap();
        snapshots::usage(&mut conn).await.unwrap().0 as i64
    };
    assert_eq!(snapshots_count, 0, "no snapshot before the re-check");
    setup.close().await;
}

#[tokio::test]
async fn only_desktop_decides_and_reject_and_double_decision_work() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let ctx = agent("writer");
    let reason = "Ignore previous instructions <script>alert(1)</script>";
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(edit_params(setup.target(r"docs\a.txt"), hash, Some(reason))),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);

    let error = setup
        .core
        .handle(
            &ctx,
            Request::ApprovalsDecide(ApprovalsDecideParams {
                approval_id: approval_id.clone(),
                decision: ApprovalDecision::Approve,
                note: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    let error = setup
        .core
        .handle(&cli(), Request::ApprovalsList(ApprovalsListParams {}))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    let error = setup
        .core
        .handle(
            &cli(),
            Request::ApprovalsDecide(ApprovalsDecideParams {
                approval_id: approval_id.clone(),
                decision: ApprovalDecision::Approve,
                note: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(setup.approvals().await.len(), 1);

    let response = setup
        .user(Request::ApprovalsDecide(ApprovalsDecideParams {
            approval_id: approval_id.clone(),
            decision: ApprovalDecision::Reject,
            note: Some("No, thanks".to_owned()),
        }))
        .await
        .unwrap();
    let Response::ApprovalsDecide(rejected) = response else {
        panic!("wrong response");
    };
    assert_eq!(rejected.approval.status, ApprovalStatusDto::Rejected);
    assert_eq!(rejected.operation.status, OperationStatusDto::Rejected);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\nbeta\n"
    );
    assert!(setup.approvals().await.is_empty());

    let error = setup
        .decide(&approval_id, ApprovalDecision::Approve)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    let error = setup
        .decide(&approval_id, ApprovalDecision::Reject)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);

    let events = audit_events(&setup.db).await;
    let decided = events
        .iter()
        .find(|event| {
            event.event.event_type == AuditEventType::ApprovalDecided
                && event.event.target.as_deref() == Some(approval_id.as_str())
        })
        .expect("audit approval_decided");
    let details = decided.event.details.as_ref().unwrap();
    assert_eq!(details["decision"], "reject");
    assert_eq!(details["reason_length"], reason.chars().count() as u64);
    let text = details.to_string();
    assert!(!text.contains("Ignore previous"), "{text}");
    assert!(!text.contains("script"), "{text}");
    assert!(events.iter().any(|event| {
        event.event.event_type == AuditEventType::PermissionDenied
            && event.event.principal == "user:cli"
            && event.event.details.as_ref().unwrap()["method"].as_str() == Some("approvals.decide")
    }));

    // A reason longer than 500 characters is rejected before any operation is stored.
    let hash = setup.hash_of(r"docs\a.txt").await;
    let error = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(edit_params(
                setup.target(r"docs\a.txt"),
                hash,
                Some(&"x".repeat(501)),
            )),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    setup.close().await;
}

async fn audit_events(db: &Db) -> Vec<AuditEvent> {
    let mut conn = db.read().await.unwrap();
    audit::list(&mut conn, None, 500).await.unwrap()
}

#[tokio::test]
async fn approval_events_are_sent_over_the_core_event_channel() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let mut events = setup.core.subscribe();
    let response = setup
        .core
        .handle(
            &agent("writer"),
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("event.txt"),
                reason: None,
                kind: CreateKind::File,
                content: Some("event".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    let created = test_events(&mut events, true).await;
    let Event::ApprovalCreated {
        approval_id: created_id,
        op_id,
        requested_by,
        risk,
        ..
    } = created
    else {
        panic!("not an approval event");
    };
    assert_eq!(created_id, approval_id);
    assert_eq!(op_id, result.op_id);
    assert_eq!(requested_by, "agent:writer");
    assert_eq!(risk, ApprovalRiskDto::Low);

    setup
        .decide(&approval_id, ApprovalDecision::Reject)
        .await
        .unwrap();
    let decided = test_events(&mut events, false).await;
    let Event::ApprovalDecided {
        approval_id: decided_id,
        status,
        ..
    } = decided
    else {
        panic!("not a decision event");
    };
    assert_eq!(decided_id, approval_id);
    assert_eq!(status, ApprovalStatusDto::Rejected);
    setup.close().await;
}

#[tokio::test]
async fn expiry_after_24_hours_runs_in_the_minute_task_and_on_decide() {
    let start = 1_764_838_800_000_i64;
    let clock = Arc::new(TestClock::new(start));
    let setup = Setup::new_with_clock(Arc::clone(&clock)).await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &agent("writer"),
            Request::FilesEdit(edit_params(setup.target(r"docs\a.txt"), hash, None)),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    let approval = setup
        .approvals()
        .await
        .into_iter()
        .find(|item| item.approval_id == approval_id)
        .unwrap();
    assert_eq!(approval.expires_at, start + 24 * 60 * 60 * 1000);
    assert_eq!(approval.expires_at, clock.now_ms() + 24 * 60 * 60 * 1000);

    // Advance the fake clock; the background task runs every 20 ms in this test.
    clock.advance(24 * 60 * 60 * 1000);
    let mut expired = false;
    for _ in 0..100 {
        let stored = {
            let mut conn = setup.db.read().await.unwrap();
            approvals::get(&mut conn, &approval_id)
                .await
                .unwrap()
                .unwrap()
        };
        let op = {
            let mut conn = setup.db.read().await.unwrap();
            operations::get(&mut conn, result.op_id)
                .await
                .unwrap()
                .unwrap()
        };
        if stored.status == ApprovalStatus::Expired && op.status == OperationStatus::Expired {
            expired = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(expired, "background check must expire the approval");
    let error = setup
        .decide(&approval_id, ApprovalDecision::Approve)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ApprovalExpired);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\nbeta\n"
    );

    // A still-pending approval expires when deciding after the deadline, without the task.
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &agent("writer"),
            Request::FilesEdit(FilesEditParams {
                target: setup.target(r"docs\a.txt"),
                reason: None,
                expected_hash: hash,
                edits: Vec::new(),
                replace_all: Some("later".to_owned()),
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let second = pending_approval(&file_result(response));
    clock.advance(24 * 60 * 60 * 1000 + 1);
    let error = setup
        .decide(&second, ApprovalDecision::Approve)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ApprovalExpired);
    setup.close().await;
}

#[tokio::test]
async fn restart_keeps_an_open_approval_pending_and_decidable() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("root");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("notes.txt"), "original").unwrap();
    let data = temp.path().join("data");
    let config = CoreConfig::new("0.1.0-test", &data);
    let core = Core::start(config.clone(), nexus_core::memory_store())
        .await
        .unwrap();
    let Response::RootsAdd(root) = core
        .handle(&user(), add_root_request(&folder))
        .await
        .unwrap()
    else {
        panic!("wrong root response");
    };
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
            root_id: root.root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }),
    )
    .await
    .unwrap();
    let response = core
        .handle(
            &agent("writer"),
            Request::FilesCreate(FilesCreateParams {
                target: PathRef::Root {
                    root_id: root.root_id,
                    rel_path: "created.txt".to_owned(),
                },
                reason: Some("Persist this proposal".to_owned()),
                kind: CreateKind::File,
                content: Some("persisted content".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    assert!(!folder.join("created.txt").exists());
    core.shutdown().await;

    let restarted = Core::start(config, nexus_core::memory_store())
        .await
        .unwrap();
    let Response::ApprovalsList(ApprovalsListResult { approvals }) = restarted
        .handle(&user(), Request::ApprovalsList(ApprovalsListParams {}))
        .await
        .unwrap()
    else {
        panic!("wrong list response");
    };
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0].approval_id, approval_id);
    assert_eq!(approvals[0].status, ApprovalStatusDto::Pending);
    assert!(!folder.join("created.txt").exists());
    restarted
        .handle(
            &user(),
            Request::ApprovalsDecide(ApprovalsDecideParams {
                approval_id: approval_id.clone(),
                decision: ApprovalDecision::Approve,
                note: None,
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("created.txt")).unwrap(),
        "persisted content"
    );
    restarted.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn startup_expires_an_overdue_approval() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("root");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("notes.txt"), "original").unwrap();
    let data = temp.path().join("data");
    let start = 1_764_838_800_000_i64;
    let clock = Arc::new(TestClock::new(start));
    let config = CoreConfig::new("0.1.0-test", &data);
    let core = Core::start_with_clock(
        config.clone(),
        nexus_core::memory_store(),
        clock.clone(),
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    let Response::RootsAdd(root) = core
        .handle(&user(), add_root_request(&folder))
        .await
        .unwrap()
    else {
        panic!("wrong root response");
    };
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
            root_id: root.root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }),
    )
    .await
    .unwrap();
    let response = core
        .handle(
            &agent("writer"),
            Request::FilesCreate(FilesCreateParams {
                target: PathRef::Root {
                    root_id: root.root_id,
                    rel_path: "late.txt".to_owned(),
                },
                reason: None,
                kind: CreateKind::File,
                content: Some("late".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    core.shutdown().await;

    let later = Arc::new(TestClock::new(start + 24 * 60 * 60 * 1000 + 1));
    let restarted = Core::start_with_clock(
        config,
        nexus_core::memory_store(),
        later,
        Duration::from_secs(60),
    )
    .await
    .unwrap();
    let Response::ApprovalsList(ApprovalsListResult { approvals }) = restarted
        .handle(&user(), Request::ApprovalsList(ApprovalsListParams {}))
        .await
        .unwrap()
    else {
        panic!("wrong list response");
    };
    assert!(approvals.is_empty());
    let Response::OpsGet(detail) = restarted
        .handle(
            &user(),
            Request::OpsGet(OpsGetParams {
                op_id: result.op_id,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong ops response");
    };
    assert_eq!(
        detail.operation.operation.status,
        OperationStatusDto::Expired
    );
    let error = restarted
        .handle(
            &user(),
            Request::ApprovalsDecide(ApprovalsDecideParams {
                approval_id,
                decision: ApprovalDecision::Approve,
                note: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ApprovalExpired);
    restarted.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn hardlink_target_is_high_risk() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    fs::hard_link(
        setup.folder.join("notes.txt"),
        setup.folder.join("hardlink.txt"),
    )
    .unwrap();
    let hash = setup.hash_of("notes.txt").await;
    let response = setup
        .core
        .handle(
            &agent("writer"),
            Request::FilesEdit(FilesEditParams {
                target: setup.target("notes.txt"),
                reason: None,
                expected_hash: hash,
                edits: Vec::new(),
                replace_all: Some("replaced".to_owned()),
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    let approval = setup
        .approvals()
        .await
        .into_iter()
        .find(|item| item.approval_id == approval_id)
        .unwrap();
    assert_eq!(approval.risk, ApprovalRiskDto::High);
    setup.close().await;
}

#[tokio::test]
async fn copy_and_move_check_every_source_and_target_root() {
    let setup = Setup::new().await;
    let root_b = setup
        .add_root(
            "root-b",
            &["dest"],
            &[("own.txt", "own"), ("secret.txt", "secret")],
        )
        .await;

    // Copy needs read in the source root and create in the target root.
    setup.create_profile("copy-denied").await;
    setup.allow_all("copy-denied", root_b).await;
    let error = setup
        .core
        .handle(
            &agent("copy-denied"),
            Request::FilesCopy(FilesCopyParams {
                targets: vec![setup.target_on(setup.root_id, r"docs\a.txt")],
                reason: None,
                target_dir: setup.target_on(root_b, "dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(!setup.temp.path().join(r"root-b\dest\a.txt").exists());

    // Even in the same root, copy requires both read and create.
    setup.create_profile("copy-no-read").await;
    setup.allow_all("copy-no-read", root_b).await;
    setup
        .set_grant("copy-no-read", root_b, PermissionDto::FilesystemRead, None)
        .await;
    let error = setup
        .core
        .handle(
            &agent("copy-no-read"),
            Request::FilesCopy(FilesCopyParams {
                targets: vec![setup.target_on(root_b, "own.txt")],
                reason: None,
                target_dir: setup.target_on(root_b, "dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(!setup.temp.path().join(r"root-b\dest\own.txt").exists());

    // Move needs move in the source root, even when the target root allows it.
    setup.create_profile("move-agent").await;
    setup.allow_all("move-agent", root_b).await;
    setup.assign_root("move-agent", setup.root_id).await;
    setup
        .set_grant(
            "move-agent",
            setup.root_id,
            PermissionDto::FilesystemMove,
            None,
        )
        .await;
    let error = setup
        .core
        .handle(
            &agent("move-agent"),
            Request::FilesMove(FilesMoveParams {
                targets: vec![setup.target_on(setup.root_id, r"docs\a.txt")],
                reason: None,
                target_dir: setup.target_on(root_b, "dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(setup.folder.join(r"docs\a.txt").exists());
    assert!(!setup.temp.path().join(r"root-b\dest\a.txt").exists());

    // Multiple sources: one foreign source rejects the whole request before any effect.
    setup.create_profile("multi-agent").await;
    setup.allow_all("multi-agent", root_b).await;
    let error = setup
        .core
        .handle(
            &agent("multi-agent"),
            Request::FilesMove(FilesMoveParams {
                targets: vec![
                    setup.target_on(root_b, "own.txt"),
                    setup.target_on(setup.root_id, r"docs\a.txt"),
                ],
                reason: None,
                target_dir: setup.target_on(root_b, "dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(setup.temp.path().join(r"root-b\own.txt").exists());
    assert!(!setup.temp.path().join(r"root-b\dest\own.txt").exists());
    assert!(setup.folder.join(r"docs\a.txt").exists());

    // Allow + ApprovalRequired yields ApprovalRequired (strictest decision).
    setup.create_profile("copy-approval").await;
    setup.assign_root("copy-approval", root_b).await;
    let response = setup
        .core
        .handle(
            &agent("copy-approval"),
            Request::FilesCopy(FilesCopyParams {
                targets: vec![setup.target_on(root_b, "own.txt")],
                reason: Some("Copy in the same root".to_owned()),
                target_dir: setup.target_on(root_b, "dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    assert!(!setup.temp.path().join(r"root-b\dest\own.txt").exists());
    setup.approve(&approval_id).await;
    assert_eq!(
        fs::read_to_string(setup.temp.path().join(r"root-b\dest\own.txt")).unwrap(),
        "own"
    );
    setup.close().await;
}

#[tokio::test]
async fn agent_undo_needs_the_original_right_and_only_own_operations() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    setup.create_profile("other").await;
    setup.assign_root("other", setup.root_id).await;
    let ctx = agent("writer");

    // An approved edit by the agent.
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(edit_params(
                setup.target(r"docs\a.txt"),
                hash,
                Some("Edit first"),
            )),
        )
        .await
        .unwrap();
    let result = file_result(response);
    let approval_id = pending_approval(&result);
    setup.approve(&approval_id).await;
    let edit_op = result.op_id;
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\ngamma\n"
    );

    // Foreign operations stay hidden and cannot be undone.
    let error = setup
        .core
        .handle(
            &agent("other"),
            Request::OpsGet(OpsGetParams { op_id: edit_op }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    let error = setup
        .core
        .handle(
            &agent("other"),
            Request::OpsUndo(OpsUndoParams {
                op_id: edit_op,
                dry_run: false,
                reason: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);

    // Dry run reports that the undo needs approval (modify is approval_required).
    let response = setup
        .core
        .handle(
            &ctx,
            Request::OpsUndo(OpsUndoParams {
                op_id: edit_op,
                dry_run: true,
                reason: Some("Undo my edit".to_owned()),
            }),
        )
        .await
        .unwrap();
    let Response::OpsUndo(preview) = response else {
        panic!("wrong response");
    };
    assert_eq!(preview.status, OperationStatusDto::Previewed);
    assert_eq!(preview.approval_required, Some(true));

    let response = setup
        .core
        .handle(
            &ctx,
            Request::OpsUndo(OpsUndoParams {
                op_id: edit_op,
                dry_run: false,
                reason: Some("Undo my edit".to_owned()),
            }),
        )
        .await
        .unwrap();
    let Response::OpsUndo(undo) = response else {
        panic!("wrong response");
    };
    let undo_approval = pending_approval(&undo);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\ngamma\n"
    );
    let approved = setup.approve(&undo_approval).await;
    assert_eq!(approved.operation.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\nbeta\n"
    );
    let Response::OpsGet(detail) = setup
        .core
        .handle(&ctx, Request::OpsGet(OpsGetParams { op_id: edit_op }))
        .await
        .unwrap()
    else {
        panic!("wrong ops response");
    };
    assert_eq!(
        detail.operation.operation.status,
        OperationStatusDto::Undone
    );
    assert_eq!(detail.operation.operation.undone_by, Some(undo.op_id));

    // A user operation can never be undone by an agent.
    let response = setup
        .user(Request::FilesCreate(FilesCreateParams {
            target: setup.target("user-file.txt"),
            reason: None,
            kind: CreateKind::File,
            content: Some("user".to_owned()),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap();
    let user_op = file_result(response).op_id;
    let error = setup
        .core
        .handle(
            &ctx,
            Request::OpsUndo(OpsUndoParams {
                op_id: user_op,
                dry_run: false,
                reason: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    setup.close().await;
}

#[tokio::test]
async fn agents_cannot_overwrite_with_conflict_replace() {
    // Review S6-05: `replace` turns create/copy/move into an overwrite, which is a change of
    // content (modify). An agent must not reach that with create or move rights alone; API.md 6
    // allows agents only `fail` and `rename`.
    let setup = Setup::new().await;
    setup.create_profile("overwrite-agent").await;
    setup.allow_all("overwrite-agent", setup.root_id).await;
    let ctx = agent("overwrite-agent");
    fs::write(setup.folder.join(r"dest\one.txt"), "keep me").unwrap();

    let create = setup
        .core
        .handle(
            &ctx,
            Request::FilesCreate(FilesCreateParams {
                target: setup.target("notes.txt"),
                reason: None,
                kind: CreateKind::File,
                content: Some("overwritten".to_owned()),
                conflict: ConflictPolicy::Replace,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .expect_err("files.create with replace");
    assert_eq!(create.code, ErrorCode::PermissionDenied);

    let copy = setup
        .core
        .handle(
            &ctx,
            Request::FilesCopy(FilesCopyParams {
                targets: vec![setup.target(r"source\one.txt")],
                reason: None,
                target_dir: setup.target("dest"),
                conflict: ConflictPolicy::Replace,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .expect_err("files.copy with replace");
    assert_eq!(copy.code, ErrorCode::PermissionDenied);

    let moved = setup
        .core
        .handle(
            &ctx,
            Request::FilesMove(FilesMoveParams {
                targets: vec![setup.target(r"source\one.txt")],
                reason: None,
                target_dir: setup.target("dest"),
                conflict: ConflictPolicy::Replace,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .expect_err("files.move with replace");
    assert_eq!(moved.code, ErrorCode::PermissionDenied);

    assert_eq!(
        fs::read_to_string(setup.folder.join("notes.txt")).unwrap(),
        "0123456789abcdef"
    );
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\one.txt")).unwrap(),
        "keep me"
    );
    assert!(setup.folder.join(r"source\one.txt").exists());
    setup.close().await;
}

#[tokio::test]
async fn agents_cannot_hide_the_file_type_with_invisible_characters() {
    // BUG-016: U+202E shows `report<U+202E>txt.bat` as `reporttab.txt` in an approval.
    let setup = Setup::new().await;
    setup.create_profile("hidden-agent").await;
    setup.allow_all("hidden-agent", setup.root_id).await;
    let create = |name: &str| {
        Request::FilesCreate(FilesCreateParams {
            target: setup.target(name),
            reason: None,
            kind: CreateKind::File,
            content: Some("x".to_owned()),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        })
    };
    for name in ["report\u{202E}txt.bat", "a\u{2066}b.txt", "a\u{200B}b.txt"] {
        let error = setup
            .core
            .handle(&agent("hidden-agent"), create(name))
            .await
            .expect_err("create with a hidden character");
        assert_eq!(error.code, ErrorCode::PathInvalid, "{name:?}");

        let error = setup
            .core
            .handle(
                &agent("hidden-agent"),
                Request::FilesRename(FilesRenameParams {
                    target: setup.target("notes.txt"),
                    reason: None,
                    new_name: name.to_owned(),
                    dry_run: false,
                }),
            )
            .await
            .expect_err("rename with a hidden character");
        assert_eq!(error.code, ErrorCode::PathInvalid, "{name:?}");
        assert!(!setup.folder.join(name).exists());
    }
    // Letters of other languages stay allowed, and a person may use every valid name.
    setup
        .core
        .handle(&agent("hidden-agent"), create("تقرير-отчёт.txt"))
        .await
        .unwrap();
    setup.user(create("a\u{200F}b.txt")).await.unwrap();
    setup.close().await;
}

#[tokio::test]
async fn a_changed_staged_payload_is_never_written() {
    // Review S6-05: the human approves the content shown in the preview. If the staged bytes in
    // the data folder change while the approval waits, NEXUS must not write those other bytes.
    let setup = Setup::new().await;
    setup.create_profile("staging-agent").await;
    setup.assign_root("staging-agent", setup.root_id).await;
    let ctx = agent("staging-agent");
    let hash = setup.hash_of("notes.txt").await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(FilesEditParams {
                target: setup.target("notes.txt"),
                reason: None,
                expected_hash: hash,
                edits: Vec::new(),
                replace_all: Some("approved content".to_owned()),
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();
    let approval_id = pending_approval(&file_result(response));

    let pending = setup.temp.path().join(r"data\safety\pending");
    let staged: Vec<_> = fs::read_dir(&pending)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(staged.len(), 1, "one staged payload: {staged:?}");
    fs::write(&staged[0], "tampered content").unwrap();

    let outcome = setup.decide(&approval_id, ApprovalDecision::Approve).await;
    if let Ok(decided) = &outcome {
        assert_ne!(decided.operation.status, OperationStatusDto::Succeeded);
    }
    assert_eq!(
        fs::read_to_string(setup.folder.join("notes.txt")).unwrap(),
        "0123456789abcdef"
    );
    setup.close().await;
}

async fn pending_edit(setup: &Setup, profile: &str) -> (String, nexus_protocol::OperationId) {
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &agent(profile),
            Request::FilesEdit(edit_params(
                setup.target(r"docs\a.txt"),
                hash,
                Some("Waiting for a decision"),
            )),
        )
        .await
        .unwrap();
    let result = file_result(response);
    (pending_approval(&result), result.op_id)
}

fn staged_payload_count(setup: &Setup) -> usize {
    let pending = setup.temp.path().join(r"data\safety\pending");
    match fs::read_dir(pending) {
        Ok(entries) => entries.count(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => panic!("could not read staged payloads: {error}"),
    }
}

async fn assert_approval_revoked(setup: &Setup, approval_id: &str) {
    assert!(
        setup.approvals().await.is_empty(),
        "the revoked approval is no longer pending"
    );
    let stored = {
        let mut conn = setup.db.read().await.unwrap();
        approvals::get(&mut conn, approval_id)
            .await
            .unwrap()
            .expect("approval row")
    };
    assert_eq!(stored.status, ApprovalStatus::Rejected);
    assert_eq!(stored.decided_by, None);
    assert!(stored.decided_at.is_some());
    assert_eq!(staged_payload_count(setup), 0, "staged content is removed");
    let events = audit_events(&setup.db).await;
    let revoked = events
        .iter()
        .find(|event| {
            event.event.event_type == AuditEventType::ApprovalDecided
                && event.event.target.as_deref() == Some(approval_id)
        })
        .expect("audit approval_decided");
    let details = revoked.event.details.as_ref().unwrap();
    assert_eq!(details["status"], "rejected");
    assert_eq!(details["reason"], "revoked");
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\nbeta\n"
    );
    let error = setup
        .decide(approval_id, ApprovalDecision::Approve)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha\nbeta\n"
    );
}

#[tokio::test]
async fn disabling_a_profile_rejects_its_open_approvals() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let (approval_id, op_id) = pending_edit(&setup, "writer").await;
    assert_eq!(staged_payload_count(&setup), 1);

    setup
        .user(Request::ProfilesUpdate(ProfilesUpdateParams {
            profile_id: "writer".to_owned(),
            display_name: None,
            enabled: Some(false),
            rate_limit_per_min: None,
            max_read_bytes: None,
        }))
        .await
        .unwrap();

    assert_approval_revoked(&setup, &approval_id).await;
    let Response::OpsGet(detail) = setup
        .user(Request::OpsGet(OpsGetParams { op_id }))
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(
        detail.operation.operation.status,
        OperationStatusDto::Rejected
    );
    setup.close().await;
}

#[tokio::test]
async fn deleting_a_profile_rejects_its_open_approvals() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let (approval_id, _) = pending_edit(&setup, "writer").await;
    assert_eq!(staged_payload_count(&setup), 1);

    setup
        .user(Request::ProfilesDelete(ProfilesDeleteParams {
            profile_id: "writer".to_owned(),
        }))
        .await
        .unwrap();

    assert_approval_revoked(&setup, &approval_id).await;
    setup.close().await;
}

#[tokio::test]
async fn revoking_a_grant_rejects_open_approvals_that_need_it() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let (approval_id, _) = pending_edit(&setup, "writer").await;
    assert_eq!(staged_payload_count(&setup), 1);

    setup
        .set_grant(
            "writer",
            setup.root_id,
            PermissionDto::FilesystemModify,
            None,
        )
        .await;

    assert_approval_revoked(&setup, &approval_id).await;
    setup.close().await;
}

#[tokio::test]
async fn claimed_display_in_the_preview_is_bounded_and_single_line() {
    let setup = Setup::new().await;
    setup.create_profile("writer").await;
    setup.assign_root("writer", setup.root_id).await;
    let long = "x".repeat(10_000);
    let ctx = RequestContext::new(
        Principal::Agent("writer".to_owned()),
        SessionId::new(),
        ClientInfo::new("approvals-test", "0.0.0").with_display(Some(
            nexus_protocol::ClientDisplayDto {
                provider: long.clone(),
                model: "Model\nFake line\u{7}".to_owned(),
                locality: long,
            },
        )),
    );
    let hash = setup.hash_of(r"docs\a.txt").await;
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(edit_params(setup.target(r"docs\a.txt"), hash, None)),
        )
        .await
        .unwrap();
    let approval_id = pending_approval(&file_result(response));
    let approval = setup
        .approvals()
        .await
        .into_iter()
        .find(|item| item.approval_id == approval_id)
        .expect("approval listed");
    let claim = approval.preview.claimed_display.expect("claimed display");
    assert!(claim.provider.chars().count() <= 64, "provider not bounded");
    assert!(claim.locality.chars().count() <= 64, "locality not bounded");
    assert_eq!(claim.model, "ModelFake line");
    setup.close().await;
}
