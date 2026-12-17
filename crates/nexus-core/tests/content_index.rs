//! Automatic content extraction after scans and watcher changes (S4-04).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_protocol::{
    Request, Response, RootsAddParams, SearchContentParams, SearchFilesResult, SearchFilter,
    SettingValue, SettingsSetParams, SystemStatusParams,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    temp: TempDir,
    folder: PathBuf,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir(&folder).unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            nexus_core::memory_store(),
        )
        .await
        .unwrap();
        let response = core
            .handle(
                &context(),
                Request::RootsAdd(RootsAddParams {
                    path: folder.to_str().unwrap().to_owned(),
                    display_name: None,
                }),
            )
            .await
            .unwrap();
        let Response::RootsAdd(_) = response else {
            panic!("wrong response");
        };
        Self { core, temp, folder }
    }

    fn write(&self, name: &str, content: &str) {
        fs::write(self.folder.join(name), content).unwrap();
    }

    async fn indexes(&self, files: u64) {
        for _ in 0..600 {
            let Ok(Response::SystemStatus(status)) = self
                .core
                .handle(&context(), Request::SystemStatus(SystemStatusParams {}))
                .await
            else {
                panic!("status failed");
            };
            if let Some(index) = status.index
                && !index.scanning
                && index.files >= files
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the index did not become ready");
    }

    async fn content(&self, query: &str) -> SearchFilesResult {
        let response = self
            .core
            .handle(
                &context(),
                Request::SearchContent(SearchContentParams {
                    query: query.to_owned(),
                    root_ids: Vec::new(),
                    filter: SearchFilter::default(),
                    limit: None,
                    cursor: None,
                }),
            )
            .await
            .unwrap();
        let Response::SearchContent(result) = response else {
            panic!("wrong response");
        };
        result
    }

    /// Waits until the content search returns exactly `expected` names.
    async fn content_becomes(&self, query: &str, expected: &[&str]) {
        for _ in 0..600 {
            let result = self.content(query).await;
            let names: Vec<String> = result.items.iter().map(|item| item.name.clone()).collect();
            if names == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let result = self.content(query).await;
        let names: Vec<String> = result.items.iter().map(|item| item.name.clone()).collect();
        panic!("content search for {query:?} stayed at {names:?}, expected {expected:?}");
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }
}

fn context() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("content-test", "0.0.0"),
    )
}

#[tokio::test]
async fn a_scan_indexes_the_content_of_text_files() {
    let setup = Setup::new().await;
    setup.write("notes.txt", "the quick brown fox");
    setup.indexes(1).await;
    setup.content_becomes("quick", &["notes.txt"]).await;
    setup.content_becomes("quick brown", &["notes.txt"]).await;
    setup
        .content_becomes("\"quick brown\"", &["notes.txt"])
        .await;
    setup.content_becomes("qui*", &["notes.txt"]).await;
    setup.close().await;
}

#[tokio::test]
async fn a_change_outside_updates_the_indexed_words() {
    let setup = Setup::new().await;
    setup.write("notes.txt", "alpha text");
    setup.indexes(1).await;
    setup.content_becomes("alpha", &["notes.txt"]).await;

    setup.write("notes.txt", "beta text with more letters");
    setup.content_becomes("beta", &["notes.txt"]).await;
    setup.content_becomes("alpha", &[]).await;
    setup.close().await;
}

#[tokio::test]
async fn switching_content_search_off_removes_the_stored_text() {
    let setup = Setup::new().await;
    setup.write("notes.txt", "alpha text");
    setup.indexes(1).await;
    setup.content_becomes("alpha", &["notes.txt"]).await;

    let response = setup
        .core
        .handle(
            &context(),
            Request::SettingsSet(SettingsSetParams {
                key: "index.content.enabled".to_owned(),
                value: SettingValue::Bool(false),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(response, Response::SettingsSet(_)));

    setup.content_becomes("alpha", &[]).await;
    let db = Db::open(setup.temp.path().join(r"data\database\nexus.db"))
        .await
        .unwrap();
    let mut conn = db.read().await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM content_index")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(count, 0, "content_index is empty");
    drop(conn);
    db.close().await;
    setup.close().await;
}
