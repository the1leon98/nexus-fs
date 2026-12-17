//! `roots.create_managed` (D-105, S5-08).
//!
//! A managed root is a folder that NEXUS creates itself. These tests cover creation, adoption of
//! an empty folder, refusal of a non-empty folder, the forbidden paths, links, and overlaps.

#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext};
use nexus_protocol::{
    ErrorCode, Request, Response, RootKind, RootsAddParams, RootsCreateManagedParams, SessionId,
};

fn context() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("managed-test", "0.0.0"),
    )
}

async fn start(temp: &tempfile::TempDir) -> Core {
    Core::start(
        CoreConfig::new("0.1.0-test", temp.path().join("data")),
        nexus_core::memory_store(),
    )
    .await
    .unwrap()
}

fn managed(path: &Path) -> RootsCreateManagedParams {
    RootsCreateManagedParams {
        path: Some(path.to_str().unwrap().to_owned()),
        display_name: None,
    }
}

fn junction(link: &Path, target: &Path) {
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .status()
        .unwrap();
    assert!(status.success(), "could not create the junction");
}

#[tokio::test]
async fn creates_a_managed_folder_and_marks_the_root() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let folder = temp.path().join("NEXUS");

    let response = core
        .handle(&context(), Request::RootsCreateManaged(managed(&folder)))
        .await
        .unwrap();

    let Response::RootsCreateManaged(root) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(root.kind, RootKind::Managed);
    assert_eq!(root.path, folder.to_str().unwrap());
    assert!(folder.is_dir(), "the folder was created");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);

    let roots = core
        .handle(&context(), Request::RootsList(Default::default()))
        .await
        .unwrap();
    let Response::RootsList(list) = roots else {
        panic!("wrong response: {roots:?}");
    };
    assert_eq!(list.roots.len(), 1);
    assert_eq!(list.roots[0].kind, RootKind::Managed);

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn adopts_an_existing_empty_folder() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let folder = temp.path().join("Empty");
    std::fs::create_dir(&folder).unwrap();

    let response = core
        .handle(&context(), Request::RootsCreateManaged(managed(&folder)))
        .await
        .unwrap();
    assert!(matches!(response, Response::RootsCreateManaged(_)));

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn refuses_a_non_empty_folder() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let folder = temp.path().join("Full");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("existing.txt"), "do not touch").unwrap();

    let error = core
        .handle(&context(), Request::RootsCreateManaged(managed(&folder)))
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::AlreadyExists);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "not_empty");
    assert!(folder.join("existing.txt").is_file(), "nothing was touched");

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn refuses_the_same_folder_twice() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let folder = temp.path().join("NEXUS");
    core.handle(&context(), Request::RootsCreateManaged(managed(&folder)))
        .await
        .unwrap();

    let error = core
        .handle(&context(), Request::RootsCreateManaged(managed(&folder)))
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "already_added");

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn refuses_a_folder_below_an_existing_root() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let parent = temp.path().join("Projects");
    std::fs::create_dir(&parent).unwrap();
    core.handle(
        &context(),
        Request::RootsAdd(RootsAddParams {
            path: parent.to_str().unwrap().to_owned(),
            display_name: None,
        }),
    )
    .await
    .unwrap();

    let error = core
        .handle(
            &context(),
            Request::RootsCreateManaged(managed(&parent.join("Managed"))),
        )
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "overlaps_root");
    assert!(!parent.join("Managed").exists(), "nothing was created");

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn refuses_system_folders_and_the_nexus_data_folder() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let system = format!(r"C:\Windows\NEXUS-managed-test-{}", std::process::id());
    let error = core
        .handle(
            &context(),
            Request::RootsCreateManaged(RootsCreateManagedParams {
                path: Some(system.clone()),
                display_name: None,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "system_folder");
    assert!(!Path::new(&system).exists(), "the folder was not created");

    let data = temp.path().join("data").join("Managed");
    let error = core
        .handle(&context(), Request::RootsCreateManaged(managed(&data)))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "nexus_data");
    assert!(!data.exists());

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn refuses_a_link_in_the_path() {
    let temp = tempfile::tempdir().unwrap();
    let core = start(&temp).await;
    let outside = temp.path().join("outside");
    let link = temp.path().join("link");
    std::fs::create_dir(&outside).unwrap();
    junction(&link, &outside);

    let error = core
        .handle(
            &context(),
            Request::RootsCreateManaged(managed(&link.join("Managed"))),
        )
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::ReparsePointDenied);
    assert!(!outside.join("Managed").exists(), "nothing was created");

    std::fs::remove_dir(&link).unwrap();
    core.shutdown().await;
    temp.close().unwrap();
}
