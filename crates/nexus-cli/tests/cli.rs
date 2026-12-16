//! Integration tests for the CLI over the named pipe (S5-09, S6-03).
//!
//! Every test starts a real `nexusd.exe` with its own `NEXUS_DATA_DIR`, prepares a storage area
//! through `connect_or_spawn_at`, and then runs the real `nexus` binary. The binary connects
//! through `connect_or_spawn` to the same daemon and keeps the server executable check active.

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use nexus_ipc::{PipeClient, Transport, connect_or_spawn_at, pipe_name_for_data_dir};
use nexus_protocol::{
    ClientHelloDto, ClientKind, Request, Response, RootsAddParams, SearchContentParams,
    SearchFilter, SessionHelloParams,
};
use serde_json::Value;
use tokio::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::const_new(());

struct EnvGuard {
    previous: Option<OsString>,
}

impl EnvGuard {
    fn set(data_dir: &Path) -> Self {
        let previous = std::env::var_os("NEXUS_DATA_DIR");
        // SAFETY: every test in this binary takes ENV_LOCK while changing or using the variable.
        unsafe { std::env::set_var("NEXUS_DATA_DIR", data_dir) };
        Self { previous }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: see EnvGuard::set.
        unsafe {
            match &self.previous {
                Some(value) => std::env::set_var("NEXUS_DATA_DIR", value),
                None => std::env::remove_var("NEXUS_DATA_DIR"),
            }
        }
    }
}

fn nexusd_executable() -> PathBuf {
    let current = std::env::current_exe().expect("test executable");
    for directory in current.ancestors() {
        let candidate = directory.join("nexusd.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "nexusd.exe is missing next to {}; build the workspace first",
        current.display()
    );
}

struct Fixture {
    _temp: tempfile::TempDir,
    child: Child,
    data: PathBuf,
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct StopChild(Child);

impl Drop for StopChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_daemon(exe: &Path, data_dir: &Path) -> Child {
    Command::new(exe)
        .args(["--idle-seconds", "300"])
        .env("NEXUS_DATA_DIR", data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn nexusd")
}

async fn wait_for_pipe(data_dir: &Path, exe: &Path) -> String {
    let pipe_name = pipe_name_for_data_dir(Some(data_dir)).expect("pipe name");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(client) = PipeClient::connect_to(&pipe_name, exe).await {
            drop(client);
            return pipe_name;
        }
        assert!(
            Instant::now() < deadline,
            "nexusd did not accept connections in time"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn hello(kind: ClientKind) -> SessionHelloParams {
    SessionHelloParams {
        protocol_version: "1.0".to_owned(),
        client: ClientHelloDto {
            kind,
            name: "cli-test".to_owned(),
            version: "0.0.0-test".to_owned(),
            display: None,
        },
        agent_profile: None,
    }
}

/// Creates a data folder with one root containing `alpha.txt` and `dest/`.
async fn fixture() -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let root = temp.path().join("root");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("alpha.txt"), "hello searchable world").unwrap();
    let exe = nexusd_executable();
    let child = spawn_daemon(&exe, &data);
    let _pipe = wait_for_pipe(&data, &exe).await;

    {
        let _lock = ENV_LOCK.lock().await;
        let _env = EnvGuard::set(&data);
        let client = connect_or_spawn_at(&exe).await.expect("fixture client");
        client
            .call(Request::SessionHello(hello(ClientKind::Desktop)))
            .await
            .expect("session.hello");
        client
            .call(Request::RootsAdd(RootsAddParams {
                path: root.to_str().unwrap().to_owned(),
                display_name: Some("Test Area".to_owned()),
            }))
            .await
            .expect("roots.add");

        // Wait until the background scan and content extraction are complete.
        for _ in 0..400 {
            let response = client
                .call(Request::SearchContent(SearchContentParams {
                    query: "searchable".to_owned(),
                    root_ids: Vec::new(),
                    filter: SearchFilter::default(),
                    limit: None,
                    cursor: None,
                }))
                .await
                .unwrap();
            if let Response::SearchContent(result) = response
                && !result.items.is_empty()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    Fixture {
        _temp: temp,
        child,
        data,
        root,
    }
}

fn nexus(fixture: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nexus"))
        .env("NEXUS_DATA_DIR", &fixture.data)
        .args(args)
        .stdin(Stdio::null())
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
    let fixture = fixture().await;

    let output = nexus(&fixture, &["--json", "status"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["protocol_version"], "1.0");
    assert_eq!(value["roots_total"], 1);
}

#[tokio::test]
async fn roots_list_prints_a_table_and_json() {
    let fixture = fixture().await;

    let text = nexus(&fixture, &["roots", "list"]);
    assert!(text.status.success(), "{}", stderr(&text));
    assert!(stdout(&text).contains("Test Area"));

    let json = nexus(&fixture, &["roots", "list", "--json"]);
    assert!(json.status.success(), "{}", stderr(&json));
    let value: Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(value["roots"][0]["display_name"], "Test Area");
    assert_eq!(value["roots"][0]["kind"], "native");
}

#[tokio::test]
async fn files_list_accepts_a_path_and_prints_json() {
    let fixture = fixture().await;

    let text = nexus(&fixture, &["files", "list", fixture.root.to_str().unwrap()]);
    assert!(text.status.success(), "{}", stderr(&text));
    assert!(stdout(&text).contains("alpha.txt"));

    let json = nexus(
        &fixture,
        &["files", "list", fixture.root.to_str().unwrap(), "--json"],
    );
    assert!(json.status.success(), "{}", stderr(&json));
    let value: Value = serde_json::from_str(&stdout(&json)).unwrap();
    assert_eq!(value["items"][0]["name"], "alpha.txt");
}

#[tokio::test]
async fn search_finds_names_and_content() {
    let fixture = fixture().await;

    let name = nexus(&fixture, &["search", "alpha", "--json"]);
    assert!(name.status.success(), "{}", stderr(&name));
    let value: Value = serde_json::from_str(&stdout(&name)).unwrap();
    assert_eq!(value["items"][0]["match"], "name");

    let content = nexus(&fixture, &["search", "searchable", "--content", "--json"]);
    assert!(content.status.success(), "{}", stderr(&content));
    let value: Value = serde_json::from_str(&stdout(&content)).unwrap();
    assert_eq!(value["items"][0]["match"], "content");
}

#[tokio::test]
async fn operations_history_is_empty_on_a_fresh_database() {
    let fixture = fixture().await;

    let output = nexus(&fixture, &["operations", "history", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["operations"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn file_move_dry_run_shows_the_plan_and_changes_nothing() {
    let fixture = fixture().await;
    let source = fixture.root.join("alpha.txt");
    let target = fixture.root.join("dest");
    std::fs::create_dir(&target).unwrap();

    let output = nexus(
        &fixture,
        &[
            "--json",
            "file",
            "move",
            source.to_str().unwrap(),
            target.to_str().unwrap(),
            "--dry-run",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["status"], "previewed");
    assert!(source.is_file(), "dry-run must not move the file");
    assert!(!target.join("alpha.txt").exists());
}

#[tokio::test]
async fn file_move_yes_moves_and_operations_undo_restores() {
    let fixture = fixture().await;
    let source = fixture.root.join("alpha.txt");
    let target = fixture.root.join("dest");
    std::fs::create_dir(&target).unwrap();

    let output = nexus(
        &fixture,
        &[
            "--json",
            "file",
            "move",
            source.to_str().unwrap(),
            target.to_str().unwrap(),
            "--yes",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["status"], "succeeded");
    let op_id = value["op_id"].as_str().unwrap().to_owned();
    assert!(!source.exists());
    assert!(target.join("alpha.txt").is_file());

    // Without a terminal and without --yes the undo aborts before the write request.
    let aborted = nexus(&fixture, &["operations", "undo", &op_id]);
    assert_eq!(aborted.status.code(), Some(6), "{}", stderr(&aborted));
    assert!(target.join("alpha.txt").is_file());

    let undo = nexus(&fixture, &["--json", "operations", "undo", &op_id, "--yes"]);
    assert!(undo.status.success(), "{}", stderr(&undo));
    let value: Value = serde_json::from_str(&stdout(&undo)).unwrap();
    assert_eq!(value["status"], "succeeded");
    assert!(source.is_file(), "undo must restore the original path");
    assert!(!target.join("alpha.txt").exists());
}

#[tokio::test]
async fn file_move_without_terminal_and_without_yes_aborts_before_any_write_request() {
    let fixture = fixture().await;
    let source = fixture.root.join("alpha.txt");
    let target = fixture.root.join("dest");
    std::fs::create_dir(&target).unwrap();

    let output = nexus(
        &fixture,
        &[
            "file",
            "move",
            source.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(6), "{}", stderr(&output));
    assert!(stderr(&output).contains("--yes"), "{}", stderr(&output));
    assert!(source.is_file());
    assert!(!target.join("alpha.txt").exists());

    let history = nexus(&fixture, &["operations", "history", "--json"]);
    assert!(history.status.success(), "{}", stderr(&history));
    let value: Value = serde_json::from_str(&stdout(&history)).unwrap();
    assert_eq!(
        value["operations"].as_array().unwrap().len(),
        0,
        "no request may reach the core without --yes and without a terminal"
    );
}

#[tokio::test]
async fn yes_skips_only_the_question_and_keeps_the_core_checks() {
    let fixture = fixture().await;
    let missing = fixture.root.join("missing.txt");
    let target = fixture.root.join("dest");
    std::fs::create_dir(&target).unwrap();

    let output = nexus(
        &fixture,
        &[
            "file",
            "move",
            missing.to_str().unwrap(),
            target.to_str().unwrap(),
            "--yes",
        ],
    );
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert!(!target.join("missing.txt").exists());
}

#[tokio::test]
async fn an_unknown_path_exits_with_three() {
    let fixture = fixture().await;

    let output = nexus(&fixture, &["files", "list", r"D:\definitely-not-a-root"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

#[tokio::test]
async fn an_unknown_command_exits_with_two() {
    let fixture = fixture().await;

    let output = nexus(&fixture, &["bogus"]);
    assert_eq!(output.status.code(), Some(2));
}

#[tokio::test]
async fn a_status_call_on_a_fresh_data_folder_reports_no_roots() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let exe = nexusd_executable();
    let _child = StopChild(spawn_daemon(&exe, &data));
    let _pipe = wait_for_pipe(&data, &exe).await;

    let output = Command::new(env!("CARGO_BIN_EXE_nexus"))
        .env("NEXUS_DATA_DIR", &data)
        .args(["--json", "status"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let value: Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["roots_total"], 0);
}

#[tokio::test]
async fn an_unreachable_service_exits_with_five() {
    let temp = tempfile::tempdir().unwrap();
    // Copy only the CLI binary: there is no nexusd.exe next to it, so the connection fails.
    let copied = temp.path().join("nexus.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_nexus"), &copied).unwrap();
    let data = temp.path().join("data");
    let output = Command::new(&copied)
        .env("NEXUS_DATA_DIR", &data)
        .args(["status"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("NEXUS service not reachable"),
        "{}",
        stderr(&output)
    );
}
