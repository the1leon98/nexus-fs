//! Background indexing through the core (S3-05).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Event, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::entries;
use nexus_protocol::{
    FileFilter, FileSort, FilesListParams, Request, Response, RootDto, RootId, RootsAddParams,
    RootsRemoveParams, SortOrder,
};
use tempfile::TempDir;
use tokio::sync::broadcast;

/// Long enough for a scan of a few files on a busy machine.
const EVENT_TIMEOUT: Duration = Duration::from_secs(15);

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

    async fn user(&self, request: Request) -> Response {
        self.core
            .handle(&context(Principal::UserDesktop), request)
            .await
            .unwrap()
    }

    async fn add(&self, path: &Path) -> RootDto {
        let response = self
            .user(Request::RootsAdd(RootsAddParams {
                path: path.to_str().unwrap().to_owned(),
                display_name: None,
            }))
            .await;
        let Response::RootsAdd(root) = response else {
            panic!("wrong response: {response:?}");
        };
        root
    }

    async fn remove(&self, root_id: RootId) {
        let response = self
            .user(Request::RootsRemove(RootsRemoveParams { root_id }))
            .await;
        let Response::RootsRemove(removed) = response else {
            panic!("wrong response: {response:?}");
        };
        assert_eq!(removed.root_id, root_id);
    }

    /// Reads the database of the running core through a second connection.
    async fn count_entries(&self, root_id: RootId) -> i64 {
        let db = Db::open(self.temp.path().join(r"data\database\nexus.db"))
            .await
            .unwrap();
        let mut conn = db.read().await.unwrap();
        let count = entries::count_root(&mut conn, root_id).await.unwrap();
        drop(conn);
        db.close().await;
        count
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }
}

fn config(temp: &Path) -> CoreConfig {
    CoreConfig::new("0.1.0-test", temp.join("data"))
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("index-test", "0.0.0"),
    )
}

/// Waits until the scan of `root_id` reported `done`, and returns its counters.
async fn wait_until_indexed(
    events: &mut broadcast::Receiver<Event>,
    root_id: RootId,
) -> (u64, u64) {
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .expect("the scan did not finish in time");
        if let Ok(Event::IndexProgress {
            root_id: id,
            folders,
            files,
            done,
        }) = event
            && id == root_id
            && done
        {
            return (folders, files);
        }
    }
}

#[tokio::test]
async fn adding_a_root_reports_progress_until_the_index_is_complete() {
    let setup = Setup::new().await;
    let folder = setup.folder("root");
    fs::create_dir(folder.join("docs")).unwrap();
    fs::write(folder.join(r"docs\a.txt"), "a").unwrap();
    fs::write(folder.join("b.txt"), "b").unwrap();

    let mut events = setup.core.subscribe();
    let root = setup.add(&folder).await;
    let (folders, files) = wait_until_indexed(&mut events, root.root_id).await;

    assert_eq!(files, 2, "both files were counted");
    assert!(folders >= 2, "the root and docs were counted");
    // root entry + docs + a.txt + b.txt
    assert_eq!(setup.count_entries(root.root_id).await, 4);

    let status = setup
        .user(Request::SystemStatus(nexus_protocol::SystemStatusParams {}))
        .await;
    let Response::SystemStatus(status) = status else {
        panic!("wrong response: {status:?}");
    };
    let index = status.index.expect("index progress is reported");
    assert!(!index.scanning);
    assert_eq!(index.files, 2);

    setup.close().await;
}

#[tokio::test]
async fn a_file_created_outside_is_reported_for_its_folder() {
    let setup = Setup::new().await;
    let folder = setup.folder("root");
    fs::create_dir(folder.join("docs")).unwrap();
    let mut events = setup.core.subscribe();
    let root = setup.add(&folder).await;
    wait_until_indexed(&mut events, root.root_id).await;

    fs::write(folder.join(r"docs\new.txt"), "new").unwrap();
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .expect("no index.changed event arrived");
        match event {
            Ok(Event::IndexChanged {
                root_id: id,
                rel_path,
            }) if id == root.root_id && rel_path == "docs" => break,
            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => panic!("event stream closed"),
        }
    }
    // root entry + docs + new.txt
    assert_eq!(setup.count_entries(root.root_id).await, 3);

    setup.close().await;
}

#[tokio::test]
async fn a_file_deleted_outside_disappears_after_the_grace_period() {
    let setup = Setup::new().await;
    let folder = setup.folder("root");
    fs::write(folder.join("gone.txt"), "text").unwrap();

    let mut events = setup.core.subscribe();
    let root = setup.add(&folder).await;
    wait_until_indexed(&mut events, root.root_id).await;

    fs::remove_file(folder.join("gone.txt")).unwrap();
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    loop {
        let response = setup
            .user(Request::FilesList(FilesListParams {
                root_id: root.root_id,
                rel_path: String::new(),
                sort: FileSort::Name,
                order: SortOrder::Asc,
                filter: FileFilter::default(),
                limit: None,
                cursor: None,
            }))
            .await;
        let Response::FilesList(list) = response else {
            panic!("wrong response: {response:?}");
        };
        if list.items.iter().all(|item| item.name != "gone.txt") {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the deleted file did not disappear after the grace period"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // root entry only
    assert_eq!(setup.count_entries(root.root_id).await, 1);

    setup.close().await;
}

#[tokio::test]
async fn the_last_finished_time_survives_a_restart() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("root");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.txt"), "a").unwrap();

    let core = Core::start(config(temp.path()), nexus_core::memory_store())
        .await
        .unwrap();
    let mut events = core.subscribe();
    let response = core
        .handle(
            &context(Principal::UserDesktop),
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
    wait_until_indexed(&mut events, root.root_id).await;
    let scanned_at = core
        .handle(
            &context(Principal::UserDesktop),
            Request::SystemStatus(nexus_protocol::SystemStatusParams {}),
        )
        .await
        .unwrap();
    let Response::SystemStatus(scanned_at) = scanned_at else {
        panic!("wrong response: {scanned_at:?}");
    };
    let scanned_at = scanned_at
        .index
        .expect("the index is reported")
        .last_finished_at
        .expect("a finished scan has a time");
    assert!(scanned_at > 1_700_000_000_000, "{scanned_at}");
    core.shutdown().await;

    // The folder disappears while the core is stopped, so the next start cannot finish a run and
    // the status must show the time of the run that is stored in `scan_runs`.
    fs::rename(&folder, temp.path().join("moved")).unwrap();
    let core = Core::start(config(temp.path()), nexus_core::memory_store())
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + EVENT_TIMEOUT;
    let restarted = loop {
        let response = core
            .handle(
                &context(Principal::UserDesktop),
                Request::SystemStatus(nexus_protocol::SystemStatusParams {}),
            )
            .await
            .unwrap();
        let Response::SystemStatus(status) = response else {
            panic!("wrong response: {response:?}");
        };
        if let Some(index) = status.index
            && !index.scanning
        {
            break index.last_finished_at;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the restarted core did not report a status"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    assert_eq!(restarted, Some(scanned_at));

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn removing_a_root_during_a_scan_leaves_no_rows() {
    let setup = Setup::new().await;
    let folder = setup.folder("root");
    for index in 0..2000 {
        fs::write(folder.join(format!("file_{index:04}.txt")), []).unwrap();
    }

    let root = setup.add(&folder).await;
    setup.remove(root.root_id).await;

    assert_eq!(setup.count_entries(root.root_id).await, 0);

    setup.close().await;
}
