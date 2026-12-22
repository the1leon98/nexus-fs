//! Agent profiles, permission grants, authorization and the method table (S6-04).

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::audit::{self, AuditEvent, AuditEventType};
use nexus_protocol::{
    AgentProfileDto, ConflictPolicy, CreateKind, ErrorCode, FileFilter, FileSort, FilesCopyParams,
    FilesCreateParams, FilesDeleteParams, FilesEditParams, FilesGetMetadataParams, FilesListParams,
    FilesMoveParams, FilesReadParams, FilesRenameParams, GrantDto, GrantModeDto, GrantsListParams,
    GrantsSetParams, NexusError, PathRef, PermissionDto, ProfilesCreateParams,
    ProfilesDeleteParams, ProfilesListParams, ProfilesUpdateParams, ReadEncoding, Request,
    Response, RootId, RootsAddParams, SearchFilesParams, SearchFilesResult, SearchFilter,
    SearchSort, SortOrder, SystemStatusParams, TextEdit,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    db: Db,
    root_id: RootId,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(".env"), "TOKEN=test-secret-not-real\n").unwrap();
        fs::write(folder.join("notes.txt"), "0123456789abcdef").unwrap();
        fs::write(folder.join("alpha-a.txt"), "alpha in root a").unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            nexus_core::memory_store(),
        )
        .await
        .unwrap();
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
            temp,
        };
        setup.wait_for_index(3).await;
        setup
    }

    async fn add_second_root(&self, name: &str, file: &str, content: &str) -> RootId {
        let folder: PathBuf = self.temp.path().join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(file), content).unwrap();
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

    async fn user(&self, request: Request) -> Result<Response, NexusError> {
        self.core.handle(&user(), request).await
    }

    async fn create_profile(
        &self,
        profile_id: &str,
        max_read_bytes: Option<u64>,
    ) -> AgentProfileDto {
        let response = self
            .user(Request::ProfilesCreate(ProfilesCreateParams {
                profile_id: profile_id.to_owned(),
                display_name: "Test agent".to_owned(),
                enabled: None,
                rate_limit_per_min: None,
                max_read_bytes,
            }))
            .await
            .unwrap();
        let Response::ProfilesCreate(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result.profile
    }

    async fn assign_root(&self, profile_id: &str, root_id: RootId) -> Vec<GrantDto> {
        let response = self
            .user(Request::GrantsSet(GrantsSetParams {
                profile_id: profile_id.to_owned(),
                root_id,
                assign_root: true,
                permission: None,
                mode: None,
            }))
            .await
            .unwrap();
        let Response::GrantsSet(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result.grants
    }

    async fn set_grant(
        &self,
        profile_id: &str,
        root_id: RootId,
        permission: PermissionDto,
        mode: Option<GrantModeDto>,
    ) -> Result<Vec<GrantDto>, NexusError> {
        let response = self
            .user(Request::GrantsSet(GrantsSetParams {
                profile_id: profile_id.to_owned(),
                root_id,
                assign_root: false,
                permission: Some(permission),
                mode,
            }))
            .await?;
        let Response::GrantsSet(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(result.grants)
    }

    async fn list_grants(&self, profile_id: Option<&str>) -> Vec<GrantDto> {
        let response = self
            .user(Request::GrantsList(GrantsListParams {
                profile_id: profile_id.map(str::to_owned),
            }))
            .await
            .unwrap();
        let Response::GrantsList(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result.grants
    }

    async fn audit_events(&self) -> Vec<AuditEvent> {
        let mut conn = self.db.read().await.unwrap();
        audit::list(&mut conn, None, 500).await.unwrap()
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("agents-test", "0.0.0"),
    )
}

fn user() -> RequestContext {
    context(Principal::UserDesktop)
}

fn cli() -> RequestContext {
    context(Principal::UserCli)
}

fn agent(profile_id: &str) -> RequestContext {
    context(Principal::Agent(profile_id.to_owned()))
}

fn add_root_request(folder: &std::path::Path) -> Request {
    Request::RootsAdd(RootsAddParams {
        path: folder.to_str().unwrap().to_owned(),
        display_name: None,
    })
}

fn list_params(root_id: RootId) -> FilesListParams {
    FilesListParams {
        root_id,
        rel_path: String::new(),
        sort: FileSort::Name,
        order: SortOrder::Asc,
        filter: FileFilter::default(),
        limit: None,
        cursor: None,
    }
}

fn read_params(target: PathRef) -> FilesReadParams {
    FilesReadParams {
        target,
        offset: 0,
        max_bytes: None,
        encoding: ReadEncoding::Auto,
    }
}

#[tokio::test]
async fn agent_without_grant_is_denied_and_audited_without_file_details() {
    let setup = Setup::new().await;
    setup.create_profile("no-grant-agent", None).await;
    let ctx = agent("no-grant-agent");

    let unknown_root = RootId::new();
    for request in [
        Request::FilesList(list_params(setup.root_id)),
        Request::FilesRead(read_params(setup.target("notes.txt"))),
        Request::FilesRead(read_params(setup.target("missing.txt"))),
        Request::FilesRead(read_params(PathRef::Root {
            root_id: unknown_root,
            rel_path: "notes.txt".to_owned(),
        })),
        Request::SearchFiles(SearchFilesParams {
            query: "alpha".to_owned(),
            root_ids: vec![setup.root_id],
            filter: SearchFilter::default(),
            sort: SearchSort::Relevance,
            order: SortOrder::Asc,
            limit: None,
            cursor: None,
        }),
    ] {
        let error = setup.core.handle(&ctx, request).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::PermissionDenied, "{error:?}");
        assert_eq!(
            error.message, "The caller has no permission for this request",
            "the error must not reveal whether a root or file exists"
        );
    }

    // An agent without a profile is denied the same way.
    let error = setup
        .core
        .handle(
            &agent("never-created"),
            Request::FilesList(list_params(setup.root_id)),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);

    let events = setup.audit_events().await;
    let denied: Vec<_> = events
        .iter()
        .filter(|event| {
            event.event.principal == "agent:no-grant-agent"
                && event.event.event_type == AuditEventType::PermissionDenied
        })
        .collect();
    assert!(
        denied.len() >= 5,
        "every denial is audited: {}",
        denied.len()
    );
    for (method, permission) in [
        ("files.list", "filesystem.read"),
        ("files.read", "filesystem.read"),
        ("search.files", "filesystem.search"),
    ] {
        let event = denied
            .iter()
            .find(|event| event.event.details.as_ref().unwrap()["method"].as_str() == Some(method))
            .unwrap_or_else(|| panic!("no audit event for {method}"));
        let details = event.event.details.as_ref().unwrap();
        assert_eq!(details["permission"], permission, "{method}");
        assert_eq!(
            event.event.target.as_deref(),
            details["root_id"].as_str(),
            "the audit target is the root id, never a path"
        );
        let text = details.to_string();
        assert!(!text.contains("notes.txt"), "{text}");
        assert!(!text.contains("TOKEN"), "{text}");
        assert!(!text.contains("0123456789abcdef"), "{text}");
    }
    setup.close().await;
}

#[tokio::test]
async fn agent_with_all_grantable_rights_cannot_write_or_delete() {
    let setup = Setup::new().await;
    fs::create_dir(setup.temp.path().join("root").join("dest")).unwrap();
    setup.create_profile("writer-agent", None).await;
    let grants = setup.assign_root("writer-agent", setup.root_id).await;
    assert_eq!(grants.len(), 5);
    assert!(
        grants
            .iter()
            .all(|grant| grant.permission != PermissionDto::FilesystemDelete)
    );
    let ctx = agent("writer-agent");

    // Files.delete is refused even after an explicit attempt to grant it (SEC-17, D-107).
    let error = setup
        .set_grant(
            "writer-agent",
            setup.root_id,
            PermissionDto::FilesystemDelete,
            Some(GrantModeDto::Allow),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.unwrap()["reason"], "delete_not_grantable");
    assert!(
        setup
            .list_grants(Some("writer-agent"))
            .await
            .iter()
            .all(|grant| grant.permission != PermissionDto::FilesystemDelete)
    );

    let hash = {
        let response = setup
            .user(Request::FilesGetMetadata(FilesGetMetadataParams {
                target: setup.target("notes.txt"),
                include_hash: true,
            }))
            .await
            .unwrap();
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response");
        };
        metadata.content_hash.unwrap()
    };

    let write_requests = || {
        vec![
            Request::FilesCreate(FilesCreateParams {
                reason: None,
                target: setup.target("new.txt"),
                kind: CreateKind::File,
                content: Some("must not be written".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
            Request::FilesEdit(FilesEditParams {
                reason: None,
                target: setup.target("notes.txt"),
                expected_hash: hash.clone(),
                edits: vec![TextEdit {
                    old_text: "0123".to_owned(),
                    new_text: "abcd".to_owned(),
                }],
                replace_all: None,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
            Request::FilesRename(FilesRenameParams {
                reason: None,
                target: setup.target("notes.txt"),
                new_name: "renamed.txt".to_owned(),
                dry_run: false,
            }),
            Request::FilesMove(FilesMoveParams {
                reason: None,
                targets: vec![setup.target("notes.txt")],
                target_dir: setup.target("dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
            Request::FilesCopy(FilesCopyParams {
                reason: None,
                targets: vec![setup.target("notes.txt")],
                target_dir: setup.target("dest"),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
            Request::FilesDelete(FilesDeleteParams {
                targets: vec![setup.target("notes.txt")],
                dry_run: false,
            }),
        ]
    };

    // Standard grants have create/modify/move as approval_required (S6-05): every write becomes
    // pending_approval without touching a file; delete stays PERMISSION_DENIED (SEC-17).
    for request in write_requests() {
        let method = request.method_name();
        let result = setup.core.handle(&ctx, request.clone()).await;
        if method == "files.delete" {
            let error = result.expect_err("delete must stay denied");
            assert_eq!(error.code, ErrorCode::PermissionDenied, "{request:?}");
        } else {
            let response = result.unwrap_or_else(|error| panic!("{method}: {error:?}"));
            let dto = match response {
                Response::FilesCreate(result)
                | Response::FilesEdit(result)
                | Response::FilesRename(result)
                | Response::FilesMove(result)
                | Response::FilesCopy(result) => result,
                other => panic!("wrong response for {method}: {other:?}"),
            };
            assert_eq!(
                dto.status,
                nexus_protocol::OperationStatusDto::PendingApproval,
                "{method}"
            );
            assert!(dto.approval_id.is_some(), "{method}");
        }
    }
    assert_eq!(
        fs::read_to_string(setup.temp.path().join(r"root\notes.txt")).unwrap(),
        "0123456789abcdef"
    );
    assert!(!setup.temp.path().join(r"root\new.txt").exists());
    assert!(!setup.temp.path().join(r"root\renamed.txt").exists());

    // With allow, writes execute directly; delete is still refused.
    for permission in [
        PermissionDto::FilesystemCreate,
        PermissionDto::FilesystemModify,
        PermissionDto::FilesystemMove,
    ] {
        let grants = setup
            .set_grant(
                "writer-agent",
                setup.root_id,
                permission,
                Some(GrantModeDto::Allow),
            )
            .await
            .unwrap();
        assert!(
            grants
                .iter()
                .any(|grant| grant.permission == permission && grant.mode == GrantModeDto::Allow)
        );
    }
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
    let Response::FilesCreate(result) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(result.status, nexus_protocol::OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.temp.path().join(r"root\allowed.txt")).unwrap(),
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

    let events = setup.audit_events().await;
    let delete_denied = events.iter().any(|event| {
        event.event.principal == "agent:writer-agent"
            && event.event.event_type == AuditEventType::PermissionDenied
            && event.event.details.as_ref().unwrap()["method"].as_str() == Some("files.delete")
            && event.event.details.as_ref().unwrap()["permission"].as_str()
                == Some("filesystem.delete")
    });
    assert!(delete_denied, "files.delete denial must be audited");
    setup.close().await;
}

#[tokio::test]
async fn agent_reads_respect_protection_list_and_profile_limit() {
    let setup = Setup::new().await;
    let profile = setup.create_profile("reader-agent", Some(8)).await;
    assert_eq!(profile.max_read_bytes, 8);
    setup.assign_root("reader-agent", setup.root_id).await;
    let ctx = agent("reader-agent");

    // SEC-18: protected files are refused and never expose their content.
    let error = setup
        .core
        .handle(&ctx, Request::FilesRead(read_params(setup.target(".env"))))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::SensitiveFile);
    assert_eq!(error.details.unwrap()["reason"], "sensitive_file");
    assert!(!error.message.contains("TOKEN"));

    // The profile limit caps files.read; the response is marked as truncated.
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesRead(read_params(setup.target("notes.txt"))),
        )
        .await
        .unwrap();
    let Response::FilesRead(result) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(result.content, "01234567");
    assert!(result.truncated);
    assert_eq!(result.next_offset, 8);
    assert_eq!(result.total_size, 16);
    assert_eq!(result.hash, None);

    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesRead(FilesReadParams {
                target: setup.target("notes.txt"),
                offset: 0,
                max_bytes: Some(4),
                encoding: ReadEncoding::Auto,
            }),
        )
        .await
        .unwrap();
    let Response::FilesRead(result) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(result.content, "0123");
    assert!(result.truncated);
    assert_eq!(result.next_offset, 4);

    // get_metadata returns no content hash for protected files, but the normal hash elsewhere.
    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesGetMetadata(FilesGetMetadataParams {
                target: setup.target(".env"),
                include_hash: true,
            }),
        )
        .await
        .unwrap();
    let Response::FilesGetMetadata(metadata) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(metadata.content_hash, None);

    let response = setup
        .core
        .handle(
            &ctx,
            Request::FilesGetMetadata(FilesGetMetadataParams {
                target: setup.target("notes.txt"),
                include_hash: true,
            }),
        )
        .await
        .unwrap();
    let Response::FilesGetMetadata(metadata) = response else {
        panic!("wrong response: {response:?}");
    };
    let user_hash = {
        let response = setup
            .user(Request::FilesGetMetadata(FilesGetMetadataParams {
                target: setup.target("notes.txt"),
                include_hash: true,
            }))
            .await
            .unwrap();
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response");
        };
        metadata.content_hash
    };
    assert!(metadata.content_hash.is_some());
    assert_eq!(metadata.content_hash, user_hash);
    setup.close().await;
}

#[tokio::test]
async fn profile_and_grant_methods_validate_and_audit_changes() {
    let setup = Setup::new().await;

    let created = setup.create_profile("coding-agent", None).await;
    assert_eq!(created.display_name, "Test agent");
    assert!(created.enabled);
    assert_eq!(created.rate_limit_per_min, 120);
    assert_eq!(created.max_read_bytes, 1_048_576);

    // Invalid slugs and duplicates are rejected.
    for (profile_id, reason) in [
        ("A", "invalid_profile_id"),
        ("Bad_Slug!", "invalid_profile_id"),
        ("bad_slug", "invalid_profile_id"),
    ] {
        let error = setup
            .user(Request::ProfilesCreate(ProfilesCreateParams {
                profile_id: profile_id.to_owned(),
                display_name: "Bad".to_owned(),
                enabled: None,
                rate_limit_per_min: None,
                max_read_bytes: None,
            }))
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{profile_id}");
        assert_eq!(error.details.unwrap()["reason"], reason, "{profile_id}");
    }
    let error = setup
        .user(Request::ProfilesCreate(ProfilesCreateParams {
            profile_id: "coding-agent".to_owned(),
            display_name: "Duplicate".to_owned(),
            enabled: None,
            rate_limit_per_min: None,
            max_read_bytes: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.unwrap()["reason"], "duplicate_profile");

    let response = setup
        .user(Request::ProfilesUpdate(ProfilesUpdateParams {
            profile_id: "coding-agent".to_owned(),
            display_name: Some("Coding helper".to_owned()),
            enabled: Some(false),
            rate_limit_per_min: Some(60),
            max_read_bytes: Some(4096),
        }))
        .await
        .unwrap();
    let Response::ProfilesUpdate(updated) = response else {
        panic!("wrong response");
    };
    assert_eq!(updated.profile.display_name, "Coding helper");
    assert!(!updated.profile.enabled);
    assert_eq!(updated.profile.rate_limit_per_min, 60);
    assert_eq!(updated.profile.max_read_bytes, 4096);

    let error = setup
        .user(Request::ProfilesUpdate(ProfilesUpdateParams {
            profile_id: "missing".to_owned(),
            display_name: Some("X".to_owned()),
            enabled: None,
            rate_limit_per_min: None,
            max_read_bytes: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details.unwrap()["reason"], "unknown_profile");

    let response = setup
        .user(Request::ProfilesList(ProfilesListParams {}))
        .await
        .unwrap();
    let Response::ProfilesList(list) = response else {
        panic!("wrong response");
    };
    assert_eq!(list.profiles.len(), 1);
    assert_eq!(list.profiles[0].profile_id, "coding-agent");

    // Standard rights for a root (SECURITY.md 3).
    let grants = setup.assign_root("coding-agent", setup.root_id).await;
    let modes: HashMap<_, _> = grants
        .iter()
        .map(|grant| (grant.permission, grant.mode))
        .collect();
    assert_eq!(modes.len(), 5);
    assert_eq!(modes[&PermissionDto::FilesystemRead], GrantModeDto::Allow);
    assert_eq!(modes[&PermissionDto::FilesystemSearch], GrantModeDto::Allow);
    assert_eq!(
        modes[&PermissionDto::FilesystemCreate],
        GrantModeDto::ApprovalRequired
    );
    assert_eq!(
        modes[&PermissionDto::FilesystemModify],
        GrantModeDto::ApprovalRequired
    );
    assert_eq!(
        modes[&PermissionDto::FilesystemMove],
        GrantModeDto::ApprovalRequired
    );

    // Change one right and remove another.
    let grants = setup
        .set_grant(
            "coding-agent",
            setup.root_id,
            PermissionDto::FilesystemModify,
            Some(GrantModeDto::Allow),
        )
        .await
        .unwrap();
    assert!(grants.iter().any(|grant| {
        grant.permission == PermissionDto::FilesystemModify && grant.mode == GrantModeDto::Allow
    }));
    let grants = setup
        .set_grant(
            "coding-agent",
            setup.root_id,
            PermissionDto::FilesystemSearch,
            None,
        )
        .await
        .unwrap();
    assert!(
        grants
            .iter()
            .all(|grant| grant.permission != PermissionDto::FilesystemSearch)
    );

    // A single call must not mix assign_root with a single permission.
    let error = setup
        .user(Request::GrantsSet(GrantsSetParams {
            profile_id: "coding-agent".to_owned(),
            root_id: setup.root_id,
            assign_root: true,
            permission: Some(PermissionDto::FilesystemRead),
            mode: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);

    let error = setup
        .user(Request::GrantsSet(GrantsSetParams {
            profile_id: "missing".to_owned(),
            root_id: setup.root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details.unwrap()["reason"], "unknown_profile");

    let error = setup
        .user(Request::GrantsSet(GrantsSetParams {
            profile_id: "coding-agent".to_owned(),
            root_id: RootId::new(),
            assign_root: true,
            permission: None,
            mode: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);

    // Deleting the profile removes its grants in the same transaction.
    let response = setup
        .user(Request::ProfilesDelete(ProfilesDeleteParams {
            profile_id: "coding-agent".to_owned(),
        }))
        .await
        .unwrap();
    let Response::ProfilesDelete(deleted) = response else {
        panic!("wrong response");
    };
    assert_eq!(deleted.profile_id, "coding-agent");
    assert!(setup.list_grants(Some("coding-agent")).await.is_empty());
    assert!(setup.list_grants(None).await.is_empty());

    let error = setup
        .user(Request::ProfilesDelete(ProfilesDeleteParams {
            profile_id: "coding-agent".to_owned(),
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details.unwrap()["reason"], "unknown_profile");

    let events = setup.audit_events().await;
    let changes: Vec<_> = events
        .iter()
        .filter(|event| {
            event.event.event_type == AuditEventType::GrantChanged
                && event.event.principal == "user:desktop"
        })
        .collect();
    let actions: BTreeSet<_> = changes
        .iter()
        .filter_map(|event| event.event.details.as_ref()?.get("action")?.as_str())
        .collect();
    for expected in [
        "profile_created",
        "profile_updated",
        "assign_root",
        "grant_set",
        "grant_removed",
        "profile_deleted",
    ] {
        assert!(
            actions.contains(expected),
            "missing audit action {expected}: {actions:?}"
        );
    }
    setup.close().await;
}

#[tokio::test]
async fn method_table_denies_agents_without_grants_and_cli_for_desktop_methods() {
    let setup = Setup::new().await;
    setup.create_profile("sample-agent", None).await;
    let agent_context = agent("sample-agent");

    for request in Request::sample_requests() {
        let method = request.method_name();
        let response = setup.core.handle(&agent_context, request).await;
        if method == "system.status" || method == "session.hello" {
            assert!(response.is_ok(), "{method}: {response:?}");
        } else {
            let error = response.expect_err(&format!(
                "{method} must be denied for an agent without grants"
            ));
            assert_eq!(error.code, ErrorCode::PermissionDenied, "{method}");
        }
    }

    for request in Request::sample_requests() {
        let method = request.method_name();
        if method.starts_with("profiles.") || method.starts_with("grants.") {
            let error = setup
                .core
                .handle(&cli(), request)
                .await
                .expect_err(&format!("{method} is desktop-only"));
            assert_eq!(error.code, ErrorCode::PermissionDenied, "{method}");
        }
    }

    let events = setup.audit_events().await;
    let cli_denied = events.iter().any(|event| {
        event.event.principal == "user:cli"
            && event.event.event_type == AuditEventType::PermissionDenied
            && event.event.details.as_ref().unwrap()["method"].as_str() == Some("profiles.list")
    });
    assert!(cli_denied, "desktop-only denial of the CLI is audited");
    setup.close().await;
}

#[tokio::test]
async fn roots_and_search_hide_foreign_roots_and_counters() {
    let setup = Setup::new().await;
    let root_b = setup
        .add_second_root("root-b", "alpha-b.txt", "alpha in root b")
        .await;
    setup.wait_for_index(4).await;
    setup.create_profile("limited-agent", None).await;
    setup.assign_root("limited-agent", setup.root_id).await;
    let ctx = agent("limited-agent");

    let response = setup
        .core
        .handle(&ctx, Request::RootsList(Default::default()))
        .await
        .unwrap();
    let Response::RootsList(list) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(
        list.roots
            .iter()
            .map(|root| root.root_id)
            .collect::<Vec<_>>(),
        vec![setup.root_id],
        "a foreign root must not appear"
    );

    let search = |root_ids: Vec<RootId>| {
        let core = &setup.core;
        let ctx = &ctx;
        async move {
            let response = core
                .handle(
                    ctx,
                    Request::SearchFiles(SearchFilesParams {
                        query: "alpha".to_owned(),
                        root_ids,
                        filter: SearchFilter::default(),
                        sort: SearchSort::Relevance,
                        order: SortOrder::Asc,
                        limit: None,
                        cursor: None,
                    }),
                )
                .await
                .unwrap();
            let Response::SearchFiles(result) = response else {
                panic!("wrong response: {response:?}");
            };
            result
        }
    };

    let result: SearchFilesResult = search(Vec::new()).await;
    assert_eq!(result.total, 1, "{result:?}");
    assert_eq!(result.type_counts.get("txt"), Some(&1), "{result:?}");
    assert_eq!(result.type_counts.len(), 1);
    assert!(result.items.iter().all(|hit| hit.root_id == setup.root_id));
    assert!(result.items.iter().all(|hit| hit.name == "alpha-a.txt"));
    assert!(result.index_fresh_at.is_some());

    // Requesting only the foreign root is restricted silently to nothing.
    let result = search(vec![root_b]).await;
    assert!(result.items.is_empty());
    assert_eq!(result.total, 0);
    assert!(result.type_counts.is_empty());
    assert!(!serde_json::to_string(&result).unwrap().contains("alpha-b"));
    setup.close().await;
}

#[tokio::test]
async fn a_grant_on_one_root_never_opens_another_root() {
    // Review S6-04: reads in root B with grants only in root A – by root ID and by absolute path.
    let setup = Setup::new().await;
    setup.create_profile("cross-agent", None).await;
    setup.assign_root("cross-agent", setup.root_id).await;
    let root_b = setup
        .add_second_root("other", "secret-b.txt", "content of root b")
        .await;
    let agent_context = agent("cross-agent");

    let by_id = setup
        .core
        .handle(&agent_context, Request::FilesList(list_params(root_b)))
        .await
        .expect_err("files.list in a foreign root");
    assert_eq!(by_id.code, ErrorCode::PermissionDenied);

    let read_by_id = setup
        .core
        .handle(
            &agent_context,
            Request::FilesRead(read_params(PathRef::Root {
                root_id: root_b,
                rel_path: "secret-b.txt".to_owned(),
            })),
        )
        .await
        .expect_err("files.read in a foreign root");
    assert_eq!(read_by_id.code, ErrorCode::PermissionDenied);

    let absolute = setup.temp.path().join("other").join("secret-b.txt");
    let read_by_path = setup
        .core
        .handle(
            &agent_context,
            Request::FilesRead(read_params(PathRef::Path {
                path: absolute.to_str().unwrap().to_owned(),
            })),
        )
        .await
        .expect_err("files.read by absolute path in a foreign root");
    assert!(
        !format!("{read_by_path:?}").contains("content of root b"),
        "no content of root B may leak"
    );
    assert_ne!(read_by_path.code, ErrorCode::Internal);

    // The own root still works.
    let own = setup
        .core
        .handle(
            &agent_context,
            Request::FilesRead(read_params(setup.target("notes.txt"))),
        )
        .await;
    assert!(own.is_ok(), "{own:?}");
    setup.close().await;
}

#[tokio::test]
async fn a_disabled_profile_or_an_approval_read_grant_reads_nothing() {
    // Review S6-04: a disabled profile keeps its grants but loses every access; a read grant with
    // mode approval_required never gives direct read access.
    let setup = Setup::new().await;
    setup.create_profile("paused-agent", None).await;
    setup.assign_root("paused-agent", setup.root_id).await;
    let agent_context = agent("paused-agent");
    let before = setup
        .core
        .handle(
            &agent_context,
            Request::FilesList(list_params(setup.root_id)),
        )
        .await;
    assert!(before.is_ok(), "{before:?}");

    setup
        .user(Request::ProfilesUpdate(ProfilesUpdateParams {
            profile_id: "paused-agent".to_owned(),
            display_name: None,
            enabled: Some(false),
            rate_limit_per_min: None,
            max_read_bytes: None,
        }))
        .await
        .unwrap();
    let disabled = setup
        .core
        .handle(
            &agent_context,
            Request::FilesList(list_params(setup.root_id)),
        )
        .await
        .expect_err("a disabled profile is denied");
    assert_eq!(disabled.code, ErrorCode::PermissionDenied);

    setup.create_profile("asking-agent", None).await;
    setup
        .set_grant(
            "asking-agent",
            setup.root_id,
            PermissionDto::FilesystemRead,
            Some(GrantModeDto::ApprovalRequired),
        )
        .await
        .unwrap();
    let asking = setup
        .core
        .handle(
            &agent("asking-agent"),
            Request::FilesRead(read_params(setup.target("notes.txt"))),
        )
        .await
        .expect_err("approval_required is no direct read access");
    assert_eq!(asking.code, ErrorCode::PermissionDenied);

    setup.close().await;
}

#[tokio::test]
async fn agent_tool_calls_are_audited_without_file_contents() {
    // S6-06: every tool call of an agent becomes a `tool_call` audit event in the core, with the
    // tool name, parameters without content and the result code. The MCP process never writes
    // the audit itself.
    let setup = Setup::new().await;
    setup.create_profile("mcp-agent", None).await;
    setup.assign_root("mcp-agent", setup.root_id).await;
    let ctx = RequestContext::new(
        Principal::Agent("mcp-agent".to_owned()),
        SessionId::new(),
        ClientInfo::new("nexus-mcp", "0.1.0"),
    );

    setup
        .core
        .handle(
            &ctx,
            Request::FilesRead(read_params(setup.target("notes.txt"))),
        )
        .await
        .unwrap();
    let hash = {
        let response = setup
            .user(Request::FilesGetMetadata(FilesGetMetadataParams {
                target: setup.target("notes.txt"),
                include_hash: true,
            }))
            .await
            .unwrap();
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response: {response:?}");
        };
        metadata.content_hash.unwrap()
    };
    let secret_text = "brand-new-secret-content";
    setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(FilesEditParams {
                reason: Some("test reason text".to_owned()),
                target: setup.target("notes.txt"),
                expected_hash: hash,
                edits: vec![TextEdit {
                    old_text: "0123".to_owned(),
                    new_text: secret_text.to_owned(),
                }],
                replace_all: None,
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap();

    let events = setup.audit_events().await;
    let tool_calls: Vec<_> = events
        .iter()
        .filter(|event| {
            event.event.principal == "agent:mcp-agent"
                && event.event.event_type == AuditEventType::ToolCall
        })
        .collect();
    assert_eq!(tool_calls.len(), 2, "one tool_call event per agent call");
    let read = tool_calls
        .iter()
        .find(|event| event.event.details.as_ref().unwrap()["tool"] == "read_file")
        .expect("read_file tool_call");
    assert_eq!(read.event.details.as_ref().unwrap()["result_code"], "OK");
    let edit = tool_calls
        .iter()
        .find(|event| event.event.details.as_ref().unwrap()["tool"] == "edit_file")
        .expect("edit_file tool_call");
    assert_eq!(edit.event.details.as_ref().unwrap()["result_code"], "OK");
    let serialized: String = tool_calls
        .iter()
        .filter_map(|event| event.event.details.as_ref())
        .map(|details| serde_json::to_string(details).unwrap())
        .collect();
    assert!(!serialized.contains("0123456789abcdef"));
    assert!(!serialized.contains(secret_text));
    assert!(!serialized.contains("test reason text"));
    setup.close().await;
}

/// SEC-25: a second name of a protected file is protected like the file itself.
#[tokio::test]
async fn sec_25_a_hardlink_alias_of_a_protected_file_is_protected() {
    let setup = Setup::new().await;
    setup.create_profile("writer-agent", None).await;
    setup.assign_root("writer-agent", setup.root_id).await;
    let ctx = agent("writer-agent");
    let folder = setup.temp.path().join("root");
    fs::hard_link(folder.join(".env"), folder.join("public.txt")).unwrap();
    fs::create_dir(folder.join("sub")).unwrap();
    fs::hard_link(folder.join(".env"), folder.join(r"sub\inner.txt")).unwrap();
    fs::hard_link(folder.join("notes.txt"), folder.join("notes-copy.txt")).unwrap();
    let hash = format!(
        "blake3:{}",
        nexus_filesystem::hash_bytes(b"TOKEN=test-secret-not-real\n").to_hex()
    );

    let error = setup
        .core
        .handle(
            &ctx,
            Request::FilesRead(read_params(setup.target("public.txt"))),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::SensitiveFile);

    let metadata = |name: &'static str| {
        Request::FilesGetMetadata(FilesGetMetadataParams {
            target: setup.target(name),
            include_hash: true,
        })
    };
    let Response::FilesGetMetadata(alias) = setup
        .core
        .handle(&ctx, metadata("public.txt"))
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(alias.content_hash, None);

    let error = setup
        .core
        .handle(
            &ctx,
            Request::FilesEdit(FilesEditParams {
                target: setup.target("public.txt"),
                reason: None,
                expected_hash: hash,
                edits: Vec::new(),
                replace_all: Some("replaced".to_owned()),
                confirm_no_snapshot: false,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::SensitiveFile);

    // A copy would be a new file without the protected name, also inside a copied folder.
    fs::create_dir(folder.join("target")).unwrap();
    for name in ["public.txt", "sub"] {
        let error = setup
            .core
            .handle(
                &ctx,
                Request::FilesCopy(FilesCopyParams {
                    targets: vec![setup.target(name)],
                    target_dir: setup.target("target"),
                    confirm_no_snapshot: false,
                    conflict: ConflictPolicy::Fail,
                    reason: None,
                    dry_run: false,
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::SensitiveFile, "{name}");
    }

    // Hard links between ordinary files stay readable, and so does everything for the human.
    let Response::FilesRead(result) = setup
        .core
        .handle(
            &ctx,
            Request::FilesRead(read_params(setup.target("notes-copy.txt"))),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(result.content, "0123456789abcdef");
    let Response::FilesRead(result) = setup
        .user(Request::FilesRead(read_params(setup.target("public.txt"))))
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(result.content.starts_with("TOKEN="));
    setup.close().await;
}
