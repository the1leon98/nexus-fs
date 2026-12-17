//! `system.status`, `roots.*` and `volumes.list` against real folders and a real database.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::{audit, roots, volumes};
use nexus_protocol::{
    ErrorCode, NexusError, Request, Response, RootDto, RootId, RootStatus, RootsAddParams,
    RootsListParams, RootsRemoveParams, RootsUpdateParams, StatusInfo, SystemStatusParams,
    VolumesListParams,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::start(config(temp.path()), nexus_core::memory_store())
            .await
            .unwrap();
        Self { core, temp }
    }

    fn folder(&self, name: &str) -> PathBuf {
        let path = self.temp.path().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }

    async fn user(&self, request: Request) -> Result<Response, NexusError> {
        self.core
            .handle(&context(Principal::UserDesktop), request)
            .await
    }

    async fn add(&self, path: &Path) -> Result<RootDto, NexusError> {
        let response = self.user(add_request(path)).await?;
        let Response::RootsAdd(root) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(root)
    }

    /// Error code and `details.reason` of a folder that must not be added.
    async fn rejected(&self, path: &Path) -> (ErrorCode, String) {
        let error = self.add(path).await.unwrap_err();
        let details = error.details.unwrap_or_default();
        let reason = details["reason"].as_str().unwrap_or_default();
        (error.code, reason.to_owned())
    }

    async fn list(&self) -> Vec<RootDto> {
        list_as(&self.core, Principal::UserDesktop).await
    }

    async fn status(&self) -> StatusInfo {
        let request = Request::SystemStatus(SystemStatusParams {});
        let response = self.user(request).await.unwrap();
        let Response::SystemStatus(status) = response else {
            panic!("wrong response: {response:?}");
        };
        status
    }

    /// Deletes the folder. This only works once the database is closed.
    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }

    /// A second connection to the database of the running core.
    async fn db(&self) -> Db {
        let path = self.temp.path().join(r"data\database\nexus.db");
        Db::open(path).await.unwrap()
    }
}

fn config(temp: &Path) -> CoreConfig {
    CoreConfig::new("0.1.0-test", temp.join("data"))
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("core-test", "0.0.0"),
    )
}

fn add_request(path: &Path) -> Request {
    Request::RootsAdd(RootsAddParams {
        path: path.to_str().unwrap().to_owned(),
        display_name: None,
    })
}

async fn list_as(core: &Core, principal: Principal) -> Vec<RootDto> {
    let request = Request::RootsList(RootsListParams {});
    let response = core.handle(&context(principal), request).await.unwrap();
    let Response::RootsList(result) = response else {
        panic!("wrong response: {response:?}");
    };
    result.roots
}

fn invalid(reason: &str) -> (ErrorCode, String) {
    (ErrorCode::InvalidArgument, reason.to_owned())
}

#[tokio::test]
async fn status_works_for_every_principal() {
    let setup = Setup::new().await;
    for principal in [
        Principal::UserDesktop,
        Principal::UserCli,
        Principal::Agent("test-agent".to_owned()),
        Principal::AiWorkspace,
    ] {
        let request = Request::SystemStatus(SystemStatusParams {});
        let response = setup.core.handle(&context(principal), request).await;
        let Ok(Response::SystemStatus(status)) = response else {
            panic!("wrong response: {response:?}");
        };
        assert_eq!(status.server_version, "0.1.0-test");
        assert_eq!(status.protocol_version, "1.0");
        assert_eq!((status.roots_online, status.roots_total), (0, 0));
    }
    setup.close().await;
}

#[tokio::test]
async fn added_root_is_listed_and_survives_a_restart() {
    let setup = Setup::new().await;
    let root = setup.add(&setup.folder("Projekte ä")).await.unwrap();
    assert_eq!(root.display_name, "Projekte ä");
    assert!(root.path.ends_with(r"\Projekte ä"), "{}", root.path);
    assert_eq!(root.status, RootStatus::Online);
    assert!(root.total_bytes.unwrap() > 0);
    assert_eq!(setup.list().await[0].root_id, root.root_id);
    let status = setup.status().await;
    assert_eq!((status.roots_online, status.roots_total), (1, 1));

    setup.core.shutdown().await;
    let core = Core::start(config(setup.temp.path()), nexus_core::memory_store())
        .await
        .unwrap();
    let roots = list_as(&core, Principal::UserDesktop).await;
    core.shutdown().await;
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].root_id, root.root_id);
    assert_eq!(roots[0].path, root.path);
    setup.close().await;
}

#[tokio::test]
async fn overlapping_and_duplicate_roots_are_rejected() {
    let setup = Setup::new().await;
    let parent = setup.folder("parent");
    let root = setup.folder(r"parent\Root");
    let child = setup.folder(r"parent\Root\child");
    let neighbour = setup.folder(r"parent\Root2");
    let added = setup.add(&root).await.unwrap();

    assert_eq!(setup.rejected(&root).await, invalid("already_added"));
    let other_case = parent.join("ROOT");
    assert_eq!(setup.rejected(&other_case).await, invalid("already_added"));
    assert_eq!(setup.rejected(&parent).await, invalid("overlaps_root"));
    assert_eq!(setup.rejected(&child).await, invalid("overlaps_root"));

    let error = setup.add(&child).await.unwrap_err();
    let details = error.details.unwrap();
    assert_eq!(details["root_id"], added.root_id.to_string());

    setup.add(&neighbour).await.unwrap();
    assert_eq!(setup.list().await.len(), 2);
    setup.close().await;
}

#[tokio::test]
async fn simultaneous_requests_cannot_add_overlapping_roots() {
    let setup = Setup::new().await;
    let parent = setup.folder("parent");
    let child = setup.folder(r"parent\child");
    let (first, second) = tokio::join!(setup.add(&parent), setup.add(&child));
    assert!(first.is_ok() != second.is_ok(), "{first:?} {second:?}");
    assert_eq!(setup.list().await.len(), 1);
    setup.close().await;
}

#[tokio::test]
async fn system_folders_and_own_data_are_rejected() {
    let setup = Setup::new().await;
    for path in [
        r"C:\",
        r"C:\Windows",
        r"c:\windows\System32",
        r"C:\Program Files",
        r"C:\Program Files (x86)",
        r"C:\ProgramData",
    ] {
        let result = setup.rejected(Path::new(path)).await;
        assert_eq!(result, invalid("system_folder"), "{path}");
    }
    let data = setup.temp.path().join("data");
    for path in [&data, &data.join("database"), setup.temp.path()] {
        let result = setup.rejected(path).await;
        assert_eq!(result, invalid("nexus_data"), "{}", path.display());
    }
    assert!(setup.list().await.is_empty());
    setup.close().await;
}

#[tokio::test]
async fn links_cannot_hide_a_forbidden_folder_or_an_overlap() {
    let setup = Setup::new().await;
    let target = setup.folder("target");
    let junction = |name: &str, target: &Path| {
        let link = setup.temp.path().join(name);
        let output = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(target)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        link
    };
    let to_windows = junction("to-windows", Path::new(r"C:\Windows"));
    let to_target = junction("to-target", &target);

    assert_eq!(setup.rejected(&to_windows).await, invalid("system_folder"));
    let root = setup.add(&to_target).await.unwrap();
    assert!(root.path.ends_with(r"\target"), "{}", root.path);
    assert_eq!(setup.rejected(&target).await, invalid("already_added"));

    // Removes only the links, so that cleaning up never gets near their targets.
    fs::remove_dir(to_windows).unwrap();
    fs::remove_dir(to_target).unwrap();
    setup.close().await;
}

#[tokio::test]
async fn unusable_paths_are_rejected() {
    let setup = Setup::new().await;
    let file = setup.temp.path().join("file.txt");
    fs::write(&file, "x").unwrap();

    let missing = setup.temp.path().join("missing");
    assert_eq!(setup.rejected(&missing).await.0, ErrorCode::NotFound);
    assert_eq!(setup.rejected(&file).await.0, ErrorCode::InvalidArgument);
    for path in ["", "relative", r"\\server\share", r"C:\a:stream"] {
        let result = setup.rejected(Path::new(path)).await;
        assert_eq!(result.0, ErrorCode::PathInvalid, "{path}");
    }
    setup.close().await;
}

#[tokio::test]
async fn root_can_be_renamed() {
    let setup = Setup::new().await;
    let root = setup.add(&setup.folder("a")).await.unwrap();
    let rename = |root_id, name: &str| {
        Request::RootsUpdate(RootsUpdateParams {
            root_id,
            display_name: name.to_owned(),
            ai_cloud_allowed: None,
        })
    };

    let response = setup.user(rename(root.root_id, " Neu ")).await.unwrap();
    let Response::RootsUpdate(updated) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(updated.display_name, "Neu");
    assert_eq!(updated.path, root.path);
    assert_eq!(setup.list().await[0].display_name, "Neu");

    let error = setup.user(rename(root.root_id, " ")).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    let error = setup.user(rename(RootId::new(), "x")).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    setup.close().await;
}

#[tokio::test]
async fn removing_a_root_leaves_its_files_untouched() {
    let setup = Setup::new().await;
    let folder = setup.folder("a");
    fs::write(folder.join("file.txt"), "content").unwrap();
    let root = setup.add(&folder).await.unwrap();
    let request = Request::RootsRemove(RootsRemoveParams {
        root_id: root.root_id,
    });

    setup.user(request.clone()).await.unwrap();
    assert!(setup.list().await.is_empty());
    let content = fs::read_to_string(folder.join("file.txt")).unwrap();
    assert_eq!(content, "content");

    let error = setup.user(request).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    setup.add(&folder).await.unwrap();
    setup.close().await;
}

#[tokio::test]
async fn changes_are_audited_and_rejections_leave_no_trace() {
    let setup = Setup::new().await;
    let folder = setup.folder("a");
    let root = setup.add(&folder).await.unwrap();
    let root_id = root.root_id;
    setup.rejected(&folder).await;
    let rename = Request::RootsUpdate(RootsUpdateParams {
        root_id,
        display_name: "b".to_owned(),
        ai_cloud_allowed: None,
    });
    setup.user(rename).await.unwrap();
    let remove = Request::RootsRemove(RootsRemoveParams { root_id });
    setup.user(remove).await.unwrap();

    let db = setup.db().await;
    let mut conn = db.read().await.unwrap();
    let events = audit::list(&mut conn, None, 10).await.unwrap();
    drop(conn);
    db.close().await;
    let actions: Vec<_> = events
        .iter()
        .map(|event| event.event.details.as_ref().unwrap()["action"].clone())
        .collect();
    assert_eq!(actions, ["removed", "renamed", "added"]);
    for event in events {
        assert_eq!(event.event.event_type, audit::AuditEventType::RootChanged);
        assert_eq!(event.event.principal, "user:desktop");
        assert_eq!(event.event.target.as_deref(), Some(root.path.as_str()));
    }
    setup.close().await;
}

#[tokio::test]
async fn agents_neither_manage_nor_see_roots() {
    let setup = Setup::new().await;
    let root_id = setup.add(&setup.folder("a")).await.unwrap().root_id;
    let other = setup.folder("b");

    for principal in [Principal::Agent("x".to_owned()), Principal::AiWorkspace] {
        for request in [
            add_request(&other),
            Request::RootsUpdate(RootsUpdateParams {
                root_id,
                display_name: "x".to_owned(),
                ai_cloud_allowed: None,
            }),
            Request::RootsRemove(RootsRemoveParams { root_id }),
            Request::VolumesList(VolumesListParams {}),
        ] {
            let context = context(principal.clone());
            let error = setup.core.handle(&context, request).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::PermissionDenied);
        }
        // Without a grant `roots.list` is denied like every other non-free method (S6-04).
        let error = setup
            .core
            .handle(
                &context(principal.clone()),
                Request::RootsList(RootsListParams {}),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::PermissionDenied, "{principal:?}");
    }
    let listed = setup.list().await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].display_name, "a");
    setup.close().await;
}

#[tokio::test]
async fn root_is_offline_without_its_volume_and_in_error_without_its_folder() {
    let setup = Setup::new().await;
    let folder = setup.folder("a");
    let present = setup.add(&folder).await.unwrap();
    fs::remove_dir(&folder).unwrap();

    // A volume that does not exist on this computer, like an unplugged drive.
    let db = setup.db().await;
    db.write(async |conn| {
        let mut volume = volumes::list(conn).await?.remove(0);
        volume.volume_id = r"\\?\Volume{00000000-0000-0000-0000-000000000000}\".to_owned();
        volume.last_mount_point = Some(r"Q:\".to_owned());
        volumes::insert(conn, &volume).await?;
        let mut root = roots::list(conn).await?.remove(0);
        root.root_id = RootId::new();
        root.volume_id = volume.volume_id;
        root.rel_path = "Backup".to_owned();
        root.rel_path_key = "BACKUP".to_owned();
        root.created_at += 1;
        roots::insert(conn, &root).await
    })
    .await
    .unwrap();
    db.close().await;

    let listed = setup.list().await;
    assert_eq!(listed[0].root_id, present.root_id);
    assert_eq!(listed[0].status, RootStatus::Error);
    assert_eq!(listed[1].status, RootStatus::Offline);
    assert_eq!(listed[1].path, r"Q:\Backup");
    assert_eq!((listed[1].free_bytes, listed[1].total_bytes), (None, None));
    let status = setup.status().await;
    assert_eq!((status.roots_online, status.roots_total), (0, 2));
    setup.close().await;
}

#[tokio::test]
async fn root_is_found_after_the_drive_letter_changed() {
    let setup = Setup::new().await;
    let root = setup.add(&setup.folder("a")).await.unwrap();
    let db = setup.db().await;
    db.write(async |conn| {
        let mut volume = volumes::list(conn).await?.remove(0);
        volume.last_mount_point = Some(r"Q:\".to_owned());
        volumes::update(conn, &volume).await
    })
    .await
    .unwrap();

    let listed = setup.list().await;
    assert_eq!(listed[0].path, root.path);
    assert_eq!(listed[0].status, RootStatus::Online);
    let mut conn = db.read().await.unwrap();
    let stored = volumes::list(&mut conn).await.unwrap();
    drop(conn);
    db.close().await;
    let mount_point = stored[0].last_mount_point.as_deref().unwrap();
    assert!(root.path.starts_with(mount_point), "{mount_point}");
    setup.close().await;
}

#[tokio::test]
async fn volumes_are_listed_for_the_user() {
    let setup = Setup::new().await;
    let request = Request::VolumesList(VolumesListParams {});
    let response = setup.user(request).await.unwrap();
    let Response::VolumesList(result) = response else {
        panic!("wrong response: {response:?}");
    };
    let system_drive = r"C:\".to_owned();
    let system_drives = result
        .volumes
        .iter()
        .filter(|volume| volume.mount_points.contains(&system_drive));
    assert_eq!(system_drives.count(), 1);
    assert!(result.volumes.iter().all(|v| !v.mount_points.is_empty()));
    setup.close().await;
}

#[tokio::test]
async fn unusable_data_folder_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("file");
    fs::write(&file, "x").unwrap();
    let error = Core::start(CoreConfig::new("test", file), nexus_core::memory_store())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
}
