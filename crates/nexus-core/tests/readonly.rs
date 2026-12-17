//! `Core::open_readonly` and the read-only CLI contract (S5-09).

#![allow(clippy::unwrap_used)]

use std::path::Path;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext};
use nexus_protocol::{
    ConflictPolicy, CreateKind, ErrorCode, FilesCreateParams, PathRef, Request, Response,
    RootsAddParams, RootsListParams, SessionId,
};

fn context() -> RequestContext {
    RequestContext::new(
        Principal::UserCli,
        SessionId::new(),
        ClientInfo::new("readonly-test", "0.0.0"),
    )
}

async fn add_root(core: &Core, root: &Path) {
    core.handle(
        &context(),
        Request::RootsAdd(RootsAddParams {
            path: root.to_str().unwrap().to_owned(),
            display_name: None,
        }),
    )
    .await
    .unwrap();
}

fn create_request(root_id: nexus_protocol::RootId) -> Request {
    Request::FilesCreate(FilesCreateParams {
        reason: None,
        target: PathRef::Root {
            root_id,
            rel_path: "blocked.txt".to_owned(),
        },
        kind: CreateKind::File,
        content: Some("must not be written".to_owned()),
        conflict: ConflictPolicy::Fail,
        confirm_no_snapshot: false,
        dry_run: false,
    })
}

#[tokio::test]
async fn a_write_through_a_readonly_core_is_denied_and_leaves_the_database_identical() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let root = temp.path().join("root");
    std::fs::create_dir(&root).unwrap();

    let normal = Core::start(
        CoreConfig::new("0.1.0-test", &data),
        nexus_core::memory_store(),
    )
    .await
    .unwrap();
    add_root(&normal, &root).await;
    let root_id = match normal
        .handle(&context(), Request::RootsList(RootsListParams {}))
        .await
        .unwrap()
    {
        Response::RootsList(list) => list.roots[0].root_id,
        other => panic!("wrong response: {other:?}"),
    };
    normal.shutdown().await;

    let database = data.join("database").join("nexus.db");
    let before = std::fs::read(&database).unwrap();

    let readonly = Core::open_readonly(
        CoreConfig::new("0.1.0-test", &data),
        nexus_core::memory_store(),
    )
    .await
    .unwrap();
    assert!(readonly.is_readonly());
    let error = readonly
        .handle(&context(), create_request(root_id))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(!root.join("blocked.txt").exists(), "nothing was written");
    readonly.shutdown().await;

    let after = std::fs::read(&database).unwrap();
    assert_eq!(before, after, "the database file is byte-identical");

    temp.close().unwrap();
}

#[tokio::test]
async fn a_readonly_core_works_while_a_normal_core_has_the_database_open() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let root = temp.path().join("root");
    std::fs::create_dir(&root).unwrap();

    let normal = Core::start(
        CoreConfig::new("0.1.0-test", &data),
        nexus_core::memory_store(),
    )
    .await
    .unwrap();
    add_root(&normal, &root).await;

    let readonly = Core::open_readonly(
        CoreConfig::new("0.1.0-test", &data),
        nexus_core::memory_store(),
    )
    .await
    .unwrap();

    let roots = readonly
        .handle(&context(), Request::RootsList(RootsListParams {}))
        .await
        .unwrap();
    let Response::RootsList(list) = roots else {
        panic!("wrong response: {roots:?}");
    };
    assert_eq!(list.roots.len(), 1);

    let status = readonly
        .handle(&context(), Request::SystemStatus(Default::default()))
        .await
        .unwrap();
    assert!(matches!(status, Response::SystemStatus(_)));

    let error = readonly
        .handle(&context(), create_request(list.roots[0].root_id))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);

    readonly.shutdown().await;
    normal.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn a_missing_database_is_not_created() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");

    let error = Core::open_readonly(
        CoreConfig::new("0.1.0-test", &data),
        nexus_core::memory_store(),
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(!data.join("database").join("nexus.db").exists());
    temp.close().unwrap();
}
