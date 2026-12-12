//! Integration tests for the read-only CLI (S5-09).
//!
//! Every test starts a normal core once to create the database and a storage area, shuts it down,
//! and then runs the real `nexus` binary through `std::process::Command`.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext};
use nexus_protocol::{
    Request, Response, RootsAddParams, SearchContentParams, SearchFilter, SessionId,
};
use serde_json::Value;

fn context() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("cli-test", "0.0.0"),
    )
}

/// Creates a data folder with one root containing `alpha.txt` and a text file.
async fn fixture(temp: &tempfile::TempDir) -> (PathBuf, PathBuf) {
    let data = temp.path().join("data");
    let root = temp.path().join("root");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("alpha.txt"), "hello searchable world").unwrap();

    let core = Core::start(CoreConfig::new("0.1.0-test", &data))
        .await
        .unwrap();
    core.handle(
        &context(),
        Request::RootsAdd(RootsAddParams {
            path: root.to_str().unwrap().to_owned(),
            display_name: Some("Test Area".to_owned()),
        }),
    )
    .await
    .unwrap();

    // Wait until the background scan and content extraction are complete, so the read-only CLI
    // sees the same index that the desktop app would show.
    for _ in 0..400 {
        let response = core
            .handle(
                &context(),
                Request::SearchContent(SearchContentParams {
                    query: "searchable".to_owned(),
                    root_ids: Vec::new(),
                    filter: SearchFilter::default(),
                    limit: None,
                    cursor: None,
                }),
            )
            .await
            .unwrap();
        if let Response::SearchContent(result) = response
            && !result.items.is_empty()
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }

    core.shutdown().await;
    (data, root)
}

fn nexus(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nexus"))
        .env("NEXUS_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[tokio::test]
async fn status_json_reports_the_protocol_and_the_root_count() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root) = fixture(&temp).await;

    let output = nexus(&data, &["--json", "status"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["protocol_version"], "1.0");
    assert_eq!(value["roots_total"], 1);
}

#[tokio::test]
async fn roots_list_prints_a_table_and_json() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root) = fixture(&temp).await;

    let text = nexus(&data, &["roots", "list"]);
    assert!(text.status.success(), "{}", stderr(&text));
    assert!(stdout(&text).contains("Test Area"));

    let json = nexus(&data, &["roots", "list", "--json"]);
    assert!(json.status.success(), "{}", stderr(&json));
    let value: Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(value["roots"][0]["display_name"], "Test Area");
    assert_eq!(value["roots"][0]["kind"], "native");
}

#[tokio::test]
async fn files_list_accepts_a_path_and_prints_json() {
    let temp = tempfile::tempdir().unwrap();
    let (data, root) = fixture(&temp).await;

    let text = nexus(&data, &["files", "list", root.to_str().unwrap()]);
    assert!(text.status.success(), "{}", stderr(&text));
    assert!(stdout(&text).contains("alpha.txt"));

    let json = nexus(&data, &["files", "list", root.to_str().unwrap(), "--json"]);
    assert!(json.status.success(), "{}", stderr(&json));
    let value: Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(value["items"][0]["name"], "alpha.txt");
}

#[tokio::test]
async fn search_finds_names_and_content() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root) = fixture(&temp).await;

    let name = nexus(&data, &["search", "alpha", "--json"]);
    assert!(name.status.success(), "{}", stderr(&name));
    let value: Value = serde_json::from_str(&stdout(&name)).unwrap();
    assert_eq!(value["items"][0]["match"], "name");

    let content = nexus(&data, &["search", "searchable", "--content", "--json"]);
    assert!(content.status.success(), "{}", stderr(&content));
    let value: Value = serde_json::from_str(&stdout(&content)).unwrap();
    assert_eq!(value["items"][0]["match"], "content");
}

#[tokio::test]
async fn operations_history_is_empty_on_a_fresh_database() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root) = fixture(&temp).await;

    let output = nexus(&data, &["operations", "history", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["operations"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn a_missing_database_exits_with_one() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("no-database");

    let output = nexus(&data, &["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("does not exist"),
        "{}",
        stderr(&output)
    );
}

#[tokio::test]
async fn an_unknown_path_exits_with_three() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root) = fixture(&temp).await;

    let output = nexus(&data, &["files", "list", r"D:\definitely-not-a-root"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[tokio::test]
async fn an_unknown_command_exits_with_two() {
    let temp = tempfile::tempdir().unwrap();
    let (data, _root) = fixture(&temp).await;

    let output = nexus(&data, &["bogus"]);
    assert_eq!(output.status.code(), Some(2));
}
