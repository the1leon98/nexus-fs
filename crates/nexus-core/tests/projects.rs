//! `projects.*` through the core (S5-11): limits, rights, and virtual collections.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_protocol::{
    ErrorCode, FileKind, GrantsSetParams, PathRef, ProfilesCreateParams, ProjectRole,
    ProjectsAddFilesParams, ProjectsCreateParams, ProjectsGetContextParams, ProjectsListParams,
    ProjectsRemoveFilesParams, ProjectsUpdateParams, Request, Response, RootId, RootsAddParams,
    SystemStatusParams,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    root_id: RootId,
    temp: TempDir,
    folder: PathBuf,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "alpha").unwrap();
        fs::write(folder.join("b.txt"), "beta").unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            nexus_core::memory_store(),
        )
        .await
        .unwrap();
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
            panic!("wrong response");
        };
        let setup = Self {
            core,
            root_id: root.root_id,
            temp,
            folder,
        };
        setup.wait_for_index(2).await;
        setup
    }

    async fn wait_for_index(&self, files: u64) {
        for _ in 0..600 {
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
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the index did not become ready");
    }

    async fn create(&self, name: &str) -> String {
        let response = self
            .core
            .handle(
                &user(),
                Request::ProjectsCreate(ProjectsCreateParams {
                    name: name.to_owned(),
                    description: Some("A description".to_owned()),
                    ai_context: Some("Hints".to_owned()),
                    primary_root_id: None,
                }),
            )
            .await
            .unwrap();
        let Response::ProjectsCreate(result) = response else {
            panic!("wrong response");
        };
        result.project.project_id
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("projects-test", "0.0.0"),
    )
}

fn user() -> RequestContext {
    context(Principal::UserDesktop)
}

fn agent() -> RequestContext {
    context(Principal::Agent("test".to_owned()))
}

fn target(root_id: RootId, rel_path: &str) -> PathRef {
    PathRef::Root {
        root_id,
        rel_path: rel_path.to_owned(),
    }
}

#[tokio::test]
async fn projects_are_created_listed_and_changed() {
    let setup = Setup::new().await;
    let project_id = setup.create("Research").await;

    let response = setup
        .core
        .handle(&user(), Request::ProjectsList(ProjectsListParams {}))
        .await
        .unwrap();
    let Response::ProjectsList(list) = response else {
        panic!("wrong response");
    };
    assert_eq!(list.projects.len(), 1);
    assert_eq!(list.projects[0].name, "Research");
    assert_eq!(
        list.projects[0].description.as_deref(),
        Some("A description")
    );
    assert_eq!(list.projects[0].ai_context.as_deref(), Some("Hints"));
    assert!(list.projects[0].files.is_empty());

    let response = setup
        .core
        .handle(
            &user(),
            Request::ProjectsUpdate(ProjectsUpdateParams {
                project_id: project_id.clone(),
                name: Some("Studies".to_owned()),
                description: Some(String::new()),
                ai_context: Some(String::new()),
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsUpdate(changed) = response else {
        panic!("wrong response");
    };
    assert_eq!(changed.project.name, "Studies");
    assert_eq!(changed.project.description, None);
    assert_eq!(changed.project.ai_context, None);

    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsUpdate(ProjectsUpdateParams {
                project_id: "01900000-0000-7000-8000-000000000999".to_owned(),
                name: Some("Unknown".to_owned()),
                description: None,
                ai_context: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);

    setup.close().await;
}

#[tokio::test]
async fn names_and_ai_context_have_documented_limits() {
    let setup = Setup::new().await;

    for name in ["", "   ", &"a".repeat(61)] {
        let error = setup
            .core
            .handle(
                &user(),
                Request::ProjectsCreate(ProjectsCreateParams {
                    name: name.to_owned(),
                    description: None,
                    ai_context: None,
                    primary_root_id: None,
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{name:?}");
    }

    // 60 characters are accepted and names are unique ignoring case.
    setup.create(&"a".repeat(60)).await;
    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsCreate(ProjectsCreateParams {
                name: "A".repeat(60),
                description: None,
                ai_context: None,
                primary_root_id: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "duplicate_name");

    // 20,000 characters are counted, not bytes: a multi-byte character still fits.
    let long = "ä".repeat(20_000);
    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsCreate(ProjectsCreateParams {
                name: "Too much".to_owned(),
                description: None,
                ai_context: Some(format!("{long}ä")),
                primary_root_id: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);

    let response = setup
        .core
        .handle(
            &user(),
            Request::ProjectsCreate(ProjectsCreateParams {
                name: "Exactly".to_owned(),
                description: None,
                ai_context: Some(long),
                primary_root_id: None,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(response, Response::ProjectsCreate(_)));

    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsCreate(ProjectsCreateParams {
                name: "Over".to_owned(),
                description: None,
                ai_context: Some("ä".repeat(20_001)),
                primary_root_id: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);

    setup.close().await;
}

#[tokio::test]
async fn files_are_added_and_removed_without_moving_them() {
    let setup = Setup::new().await;
    let project_id = setup.create("Research").await;

    let response = setup
        .core
        .handle(
            &user(),
            Request::ProjectsAddFiles(ProjectsAddFilesParams {
                project_id: project_id.clone(),
                targets: vec![target(setup.root_id, "a.txt")],
                role: ProjectRole::Member,
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsAddFiles(added) = response else {
        panic!("wrong response");
    };
    assert_eq!(added.added, 1);
    assert_eq!(added.project.files.len(), 1);
    assert_eq!(added.project.files[0].name, "a.txt");
    assert_eq!(added.project.files[0].kind, FileKind::File);
    assert_eq!(added.project.files[0].role, ProjectRole::Member);
    assert!(
        setup.folder.join("a.txt").is_file(),
        "the file did not move"
    );

    // Adding again only changes the role, it does not duplicate the file.
    let response = setup
        .core
        .handle(
            &user(),
            Request::ProjectsAddFiles(ProjectsAddFilesParams {
                project_id: project_id.clone(),
                targets: vec![target(setup.root_id, "a.txt")],
                role: ProjectRole::KeyFile,
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsAddFiles(added) = response else {
        panic!("wrong response");
    };
    assert_eq!(added.project.files.len(), 1);
    assert_eq!(added.project.files[0].role, ProjectRole::KeyFile);

    let response = setup
        .core
        .handle(
            &user(),
            Request::ProjectsRemoveFiles(ProjectsRemoveFilesParams {
                project_id: project_id.clone(),
                targets: vec![target(setup.root_id, "a.txt")],
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsRemoveFiles(removed) = response else {
        panic!("wrong response");
    };
    assert_eq!(removed.removed, 1);
    assert!(removed.project.files.is_empty());
    assert!(
        setup.folder.join("a.txt").is_file(),
        "the file stays on disk"
    );

    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsAddFiles(ProjectsAddFilesParams {
                project_id: project_id.clone(),
                targets: vec![target(setup.root_id, "missing.txt")],
                role: ProjectRole::Member,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "not_indexed");

    let too_many = vec![target(setup.root_id, "a.txt"); 1001];
    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsAddFiles(ProjectsAddFilesParams {
                project_id: project_id.clone(),
                targets: too_many,
                role: ProjectRole::Member,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::TooLarge);

    let error = setup
        .core
        .handle(
            &user(),
            Request::ProjectsAddFiles(ProjectsAddFilesParams {
                project_id,
                targets: Vec::new(),
                role: ProjectRole::Member,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);

    setup.close().await;
}

#[tokio::test]
async fn project_context_is_paginated_and_agents_need_read_access() {
    let setup = Setup::new().await;
    let project_id = setup.create("Research").await;
    for (file, role) in [
        ("a.txt", ProjectRole::KeyFile),
        ("b.txt", ProjectRole::Member),
    ] {
        setup
            .core
            .handle(
                &user(),
                Request::ProjectsAddFiles(ProjectsAddFilesParams {
                    project_id: project_id.clone(),
                    targets: vec![target(setup.root_id, file)],
                    role,
                }),
            )
            .await
            .unwrap();
    }

    setup
        .core
        .handle(
            &user(),
            Request::ProfilesCreate(ProfilesCreateParams {
                profile_id: "context-agent".to_owned(),
                display_name: "Context agent".to_owned(),
                enabled: None,
                rate_limit_per_min: None,
                max_read_bytes: None,
            }),
        )
        .await
        .unwrap();
    setup
        .core
        .handle(
            &user(),
            Request::GrantsSet(GrantsSetParams {
                profile_id: "context-agent".to_owned(),
                root_id: setup.root_id,
                assign_root: true,
                permission: None,
                mode: None,
            }),
        )
        .await
        .unwrap();
    let ctx = context(Principal::Agent("context-agent".to_owned()));

    let response = setup
        .core
        .handle(
            &ctx,
            Request::ProjectsGetContext(ProjectsGetContextParams {
                project_id: project_id.clone(),
                limit: Some(1),
                cursor: None,
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsGetContext(first) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(first.name, "Research");
    assert_eq!(first.description.as_deref(), Some("A description"));
    assert_eq!(first.ai_context.as_deref(), Some("Hints"));
    assert_eq!(first.total, 2);
    assert_eq!(first.key_files.len(), 1);
    assert_eq!(first.key_files[0].entry.name, "a.txt");
    assert_eq!(first.key_files[0].content_hash, None);
    assert_eq!(first.files.len(), 1);
    assert_eq!(first.files[0].name, "a.txt");
    let cursor = first.next_cursor.expect("next page cursor");

    let response = setup
        .core
        .handle(
            &ctx,
            Request::ProjectsGetContext(ProjectsGetContextParams {
                project_id: project_id.clone(),
                limit: Some(1),
                cursor: Some(cursor),
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsGetContext(second) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(second.files.len(), 1);
    assert_eq!(second.files[0].name, "b.txt");
    assert_eq!(second.next_cursor, None);
    assert_eq!(second.key_files.len(), 1);

    let error = setup
        .core
        .handle(
            &agent(),
            Request::ProjectsGetContext(ProjectsGetContextParams {
                project_id,
                limit: None,
                cursor: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    setup.close().await;
}

#[tokio::test]
async fn agents_may_not_read_or_change_projects() {
    let setup = Setup::new().await;
    let project_id = setup.create("Research").await;

    let requests = [
        Request::ProjectsList(ProjectsListParams {}),
        Request::ProjectsCreate(ProjectsCreateParams {
            name: "Agent".to_owned(),
            description: None,
            ai_context: None,
            primary_root_id: None,
        }),
        Request::ProjectsUpdate(ProjectsUpdateParams {
            project_id: project_id.clone(),
            name: Some("Agent".to_owned()),
            description: None,
            ai_context: None,
        }),
        Request::ProjectsAddFiles(ProjectsAddFilesParams {
            project_id: project_id.clone(),
            targets: vec![target(setup.root_id, "a.txt")],
            role: ProjectRole::Member,
        }),
        Request::ProjectsRemoveFiles(ProjectsRemoveFilesParams {
            project_id,
            targets: vec![target(setup.root_id, "a.txt")],
        }),
    ];
    for request in requests {
        let error = setup.core.handle(&agent(), request).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::PermissionDenied);
    }

    setup.close().await;
}

#[tokio::test]
async fn project_context_skips_key_files_that_are_gone_from_disk() {
    let setup = Setup::new().await;
    let project_id = setup.create("Research").await;
    for (file, role) in [
        ("a.txt", ProjectRole::KeyFile),
        ("b.txt", ProjectRole::KeyFile),
    ] {
        setup
            .core
            .handle(
                &user(),
                Request::ProjectsAddFiles(ProjectsAddFilesParams {
                    project_id: project_id.clone(),
                    targets: vec![target(setup.root_id, file)],
                    role,
                }),
            )
            .await
            .unwrap();
    }
    std::fs::remove_file(setup.folder.join("a.txt")).unwrap();

    let response = setup
        .core
        .handle(
            &user(),
            Request::ProjectsGetContext(ProjectsGetContextParams {
                project_id,
                limit: None,
                cursor: None,
            }),
        )
        .await
        .unwrap();
    let Response::ProjectsGetContext(result) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(result.key_files.len(), 1);
    assert_eq!(result.key_files[0].entry.name, "b.txt");
    assert_eq!(result.total, 2);
    setup.close().await;
}
