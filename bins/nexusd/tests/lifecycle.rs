//! Lifecycle integration tests for `nexusd` (S6-02).
//!
//! Every test uses its own temporary data folder, which also gets its own pipe name, so no test
//! talks to the real daemon or to another test.

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{Daemon, nexusd_executable, read_logs, session_hello, system_status};
use nexus_ipc::nexus_protocol::{
    ClientKind, ConflictPolicy, CreateKind, ErrorCode, Event, FileFilter, FileSort,
    FilesCreateParams, FilesListParams, FilesMoveParams, FilesReadParams, GrantsSetParams,
    OperationStatusDto, OpsHistoryParams, PathRef, ProfilesCreateParams, Request, Response, RootId,
    RootsAddParams, SettingValue, SettingsGetParams, SettingsSetParams, SortOrder,
};
use nexus_ipc::{PipeClient, Transport};
use sqlx::Connection;
use sqlx::sqlite::SqliteConnectOptions;
use tokio::sync::broadcast;

const EXIT_TIMEOUT: Duration = Duration::from_secs(20);
const INDEX_TIMEOUT: Duration = Duration::from_secs(20);

fn junction(link: &Path, target: &Path) {
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("run mklink");
    assert!(output.status.success(), "mklink: {output:?}");
}

async fn wait_for_status(mut child: std::process::Child) -> std::process::ExitStatus {
    tokio::task::spawn_blocking(move || child.wait().expect("wait for nexusd"))
        .await
        .expect("wait task")
}

async fn open_database(data_dir: &Path) -> sqlx::SqliteConnection {
    let options = SqliteConnectOptions::new()
        .filename(data_dir.join("database").join("nexus.db"))
        .create_if_missing(false)
        .busy_timeout(Duration::from_secs(5));
    sqlx::SqliteConnection::connect_with(&options)
        .await
        .expect("open test database")
}

async fn insert_operation(data_dir: &Path, op_id: &str, status: &str) {
    let mut conn = open_database(data_dir).await;
    sqlx::query(
        "INSERT INTO operations \
         (op_id, kind, status, principal, session_id, summary, request_json, created_at) \
         VALUES (?1, 'create_file', ?2, 'user:desktop', 'test', 'open operation', '{}', 1)",
    )
    .bind(op_id)
    .bind(status)
    .execute(&mut conn)
    .await
    .expect("insert test operation");
    conn.close().await.expect("close test database connection");
}

async fn finish_operation(data_dir: &Path, op_id: &str) {
    let mut conn = open_database(data_dir).await;
    sqlx::query("UPDATE operations SET status = 'succeeded', finished_at = 2 WHERE op_id = ?1")
        .bind(op_id)
        .execute(&mut conn)
        .await
        .expect("finish test operation");
    conn.close().await.expect("close test database connection");
}

async fn open_operation_keeps_daemon_alive(status: &str, op_id: &str) {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (client, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    insert_operation(&data_dir, op_id, status).await;
    drop(client);

    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(
        daemon.is_running(),
        "an {status} operation must keep the daemon alive past the idle timeout"
    );

    finish_operation(&data_dir, op_id).await;
    let exit = daemon.wait_for_exit(EXIT_TIMEOUT).await;
    assert_eq!(exit.code(), Some(0));
}

#[tokio::test]
async fn approved_operation_keeps_daemon_alive() {
    open_operation_keeps_daemon_alive("approved", "0190f7a0-0000-7000-8000-000000000001").await;
}

#[tokio::test]
async fn running_operation_keeps_daemon_alive() {
    open_operation_keeps_daemon_alive("running", "0190f7a0-0000-7000-8000-000000000002").await;
}

async fn add_root(client: &PipeClient, path: &Path) -> RootId {
    let response = client
        .call(Request::RootsAdd(RootsAddParams {
            path: path.to_string_lossy().into_owned(),
            display_name: Some("Test root".to_owned()),
        }))
        .await
        .expect("roots.add succeeds");
    match response {
        Response::RootsAdd(root) => root.root_id,
        other => panic!("wrong response: {other:?}"),
    }
}

async fn wait_until_index_ready(client: &PipeClient) {
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        let response = system_status(client).await.expect("system.status succeeds");
        let Response::SystemStatus(status) = response else {
            panic!("wrong response: {response:?}");
        };
        if status
            .index
            .as_ref()
            .is_some_and(|index| !index.scanning && index.last_finished_at.is_some())
        {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the initial index scan did not finish: {status:?}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn wait_until_listed(client: &PipeClient, root_id: RootId, name: &str) {
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        let response = client
            .call(Request::FilesList(FilesListParams {
                root_id,
                rel_path: String::new(),
                sort: FileSort::Name,
                order: SortOrder::Asc,
                filter: FileFilter::default(),
                limit: None,
                cursor: None,
            }))
            .await
            .expect("files.list succeeds");
        let Response::FilesList(list) = response else {
            panic!("wrong response: {response:?}");
        };
        if list.index_fresh_at.is_some() && list.items.iter().any(|item| item.name == name) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the index did not pick up {name}: {list:?}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn wait_for_index_changed(events: &mut broadcast::Receiver<Event>, root_id: RootId) {
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .expect("no index.changed event arrived");
        match event {
            Ok(Event::IndexChanged { root_id: id, .. }) if id == root_id => return,
            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => panic!("event stream closed"),
        }
    }
}

#[tokio::test]
async fn idle_daemon_stops_and_logs_the_reason() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (client, hello) = daemon.connect_ready(ClientKind::Cli, None).await;
    assert_eq!(hello.principal, "user:cli");
    assert!(system_status(&client).await.is_ok());
    drop(client);

    let status = daemon.wait_for_exit(EXIT_TIMEOUT).await;
    assert_eq!(status.code(), Some(0), "idle shutdown must exit cleanly");
    let logs = read_logs(&data_dir);
    assert!(logs.contains("nexusd ready"), "{logs}");
    assert!(logs.contains("reason=\"idle\""), "{logs}");
    assert!(logs.contains("nexusd stopped"), "{logs}");
}

#[tokio::test]
async fn second_instance_exits_with_code_2_and_logs_it() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let mut first = Daemon::spawn(&data_dir, 30);
    let (_client, _hello) = first.connect_ready(ClientKind::Desktop, None).await;

    let second = Command::new(nexusd_executable())
        .args(["--idle-seconds", "30"])
        .env("NEXUS_DATA_DIR", &data_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn second nexusd");
    let output = tokio::task::spawn_blocking(move || {
        let mut second = second;
        second.wait().expect("wait for second nexusd")
    })
    .await
    .unwrap();
    assert_eq!(output.code(), Some(2));
    assert!(first.is_running(), "the first instance must keep running");
    let logs = read_logs(&data_dir);
    assert!(logs.contains("already_running"), "{logs}");
}

#[tokio::test]
async fn connected_client_keeps_daemon_alive() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (client, _hello) = daemon.connect_ready(ClientKind::Desktop, None).await;

    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(
        daemon.is_running(),
        "a connected client must keep the daemon alive past the idle timeout"
    );

    drop(client);
    let status = daemon.wait_for_exit(EXIT_TIMEOUT).await;
    assert_eq!(status.code(), Some(0));
}

#[tokio::test]
async fn two_data_folders_get_two_independent_daemons() {
    let temp_a = tempfile::tempdir().unwrap();
    let temp_b = tempfile::tempdir().unwrap();
    let data_a = temp_a.path().join("data");
    let data_b = temp_b.path().join("data");
    let mut daemon_a = Daemon::spawn(&data_a, 1);
    let mut daemon_b = Daemon::spawn(&data_b, 1);
    assert_ne!(daemon_a.pipe_name, daemon_b.pipe_name);

    let (client_a, hello_a) = daemon_a.connect_ready(ClientKind::Desktop, None).await;
    let (client_b, hello_b) = daemon_b.connect_ready(ClientKind::Desktop, None).await;
    assert_eq!(hello_a.principal, "user:desktop");
    assert_eq!(hello_b.principal, "user:desktop");
    assert_ne!(hello_a.session_id, hello_b.session_id);

    client_a
        .call(Request::SettingsSet(SettingsSetParams {
            key: "user.display_name".to_owned(),
            value: SettingValue::Text("Only A".to_owned()),
        }))
        .await
        .expect("settings.set on A");
    let response = client_b
        .call(Request::SettingsGet(SettingsGetParams {
            keys: Some(vec!["user.display_name".to_owned()]),
        }))
        .await
        .expect("settings.get on B");
    match response {
        Response::SettingsGet(result) => assert_eq!(
            result.settings[0].value,
            SettingValue::Text(String::new()),
            "the second daemon must use its own database"
        ),
        other => panic!("wrong response: {other:?}"),
    }

    drop(client_a);
    drop(client_b);
    assert_eq!(daemon_a.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));
    assert_eq!(daemon_b.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));
}

#[tokio::test]
async fn pending_approval_does_not_keep_the_daemon_alive() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_dir = temp.path().join("root");
    fs::create_dir_all(&root_dir).unwrap();

    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (desktop, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let root_id = add_root(&desktop, &root_dir).await;
    desktop
        .call(Request::ProfilesCreate(ProfilesCreateParams {
            profile_id: "agent-a".to_owned(),
            display_name: "Agent A".to_owned(),
            enabled: Some(true),
            rate_limit_per_min: None,
            max_read_bytes: None,
        }))
        .await
        .expect("profiles.create succeeds");
    desktop
        .call(Request::GrantsSet(GrantsSetParams {
            profile_id: "agent-a".to_owned(),
            root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }))
        .await
        .expect("grants.set succeeds");

    let (agent, hello) = daemon.connect_ready(ClientKind::Mcp, Some("agent-a")).await;
    assert_eq!(hello.principal, "agent:agent-a");
    let response = agent
        .call(Request::FilesCreate(FilesCreateParams {
            target: PathRef::Root {
                root_id,
                rel_path: "waiting.txt".to_owned(),
            },
            reason: Some("please create".to_owned()),
            kind: CreateKind::File,
            content: Some("content".to_owned()),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .expect("files.create returns pending approval");
    match response {
        Response::FilesCreate(result) => {
            assert_eq!(result.status, OperationStatusDto::PendingApproval);
            assert!(result.approval_id.is_some());
        }
        other => panic!("wrong response: {other:?}"),
    }

    drop(agent);
    drop(desktop);
    let status = daemon.wait_for_exit(EXIT_TIMEOUT).await;
    assert_eq!(
        status.code(),
        Some(0),
        "pending_approval must not keep the daemon alive"
    );
}

#[tokio::test]
async fn logs_never_contain_file_content() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_dir = temp.path().join("root");
    fs::create_dir_all(&root_dir).unwrap();
    let secret = "UNIQUE_FILE_CONTENT_7f3a9c0b_NOT_FOR_LOGS";
    fs::write(root_dir.join("secret.txt"), secret).unwrap();

    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (desktop, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let root_id = add_root(&desktop, &root_dir).await;
    let response = desktop
        .call(Request::FilesRead(FilesReadParams {
            target: PathRef::Root {
                root_id,
                rel_path: "secret.txt".to_owned(),
            },
            offset: 0,
            max_bytes: None,
            encoding: Default::default(),
        }))
        .await
        .expect("files.read succeeds");
    match response {
        Response::FilesRead(result) => assert_eq!(result.content, secret),
        other => panic!("wrong response: {other:?}"),
    }

    drop(desktop);
    let status = daemon.wait_for_exit(EXIT_TIMEOUT).await;
    assert_eq!(status.code(), Some(0));
    let logs = read_logs(&data_dir);
    assert!(!logs.is_empty(), "the daemon must write a log file");
    assert!(
        !logs.contains(secret),
        "the log must not contain file content: {logs}"
    );
}

#[tokio::test]
async fn unknown_agent_profile_is_rejected_and_inactive_profile_too() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (desktop, _) = daemon.connect_ready(ClientKind::Desktop, None).await;

    let rejected = daemon.connect().await;
    let error = session_hello(&rejected, ClientKind::Mcp, Some("missing"))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    drop(rejected);

    desktop
        .call(Request::ProfilesCreate(ProfilesCreateParams {
            profile_id: "disabled".to_owned(),
            display_name: "Disabled".to_owned(),
            enabled: Some(false),
            rate_limit_per_min: None,
            max_read_bytes: None,
        }))
        .await
        .expect("profiles.create succeeds");
    let inactive = daemon.connect().await;
    let error = session_hello(&inactive, ClientKind::Mcp, Some("disabled"))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    drop(inactive);
    drop(desktop);
    assert_eq!(daemon.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));
}

#[tokio::test]
async fn ctrl_break_shuts_the_daemon_down_cleanly() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let exe = nexusd_executable();
    let child = Command::new(&exe)
        .args(["--idle-seconds", "30"])
        .env("NEXUS_DATA_DIR", &data_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        // A new process group receives the break without affecting the test process.
        .creation_flags(0x0000_0200)
        .spawn()
        .expect("spawn nexusd");
    let mut daemon = Daemon {
        child,
        data_dir: data_dir.clone(),
        exe,
        pipe_name: nexus_ipc::pipe_name_for_data_dir(Some(&data_dir)).unwrap(),
    };
    let (client, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let pid = daemon.child.id();
    // SAFETY: the child was started in its own process group, so its process id is also the group
    // id; the break event only targets that live group and no other process.
    let sent = unsafe {
        windows::Win32::System::Console::GenerateConsoleCtrlEvent(
            windows::Win32::System::Console::CTRL_BREAK_EVENT,
            pid,
        )
    };
    assert!(sent.is_ok(), "GenerateConsoleCtrlEvent failed: {sent:?}");
    drop(client);
    let status = daemon.wait_for_exit(EXIT_TIMEOUT).await;
    assert_eq!(status.code(), Some(0));
    let logs = read_logs(&data_dir);
    assert!(logs.contains("ctrl_break"), "{logs}");
    assert!(logs.contains("nexusd stopped"), "{logs}");
}

#[tokio::test]
async fn events_are_delivered_after_a_change_without_any_subscriber() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_dir = temp.path().join("root");
    fs::create_dir_all(&root_dir).unwrap();
    fs::write(root_dir.join("initial.txt"), "initial").unwrap();

    let mut daemon = Daemon::spawn(&data_dir, 30);
    let (desktop, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let root_id = add_root(&desktop, &root_dir).await;
    wait_until_index_ready(&desktop).await;
    wait_until_listed(&desktop, root_id, "initial.txt").await;

    // Nobody subscribed to events yet. The change must still be indexed and the forwarder must
    // keep running.
    fs::write(root_dir.join("before-subscribe.txt"), "before").unwrap();
    wait_until_listed(&desktop, root_id, "before-subscribe.txt").await;

    let mut events = desktop.events();
    desktop
        .subscribe_events()
        .await
        .expect("events.subscribe succeeds");
    fs::write(root_dir.join("after-subscribe.txt"), "after").unwrap();
    wait_for_index_changed(&mut events, root_id).await;
}

#[tokio::test]
async fn events_continue_after_a_subscriber_leaves() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_dir = temp.path().join("root");
    fs::create_dir_all(&root_dir).unwrap();
    fs::write(root_dir.join("initial.txt"), "initial").unwrap();

    let mut daemon = Daemon::spawn(&data_dir, 30);
    let (desktop, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let root_id = add_root(&desktop, &root_dir).await;
    wait_until_index_ready(&desktop).await;
    wait_until_listed(&desktop, root_id, "initial.txt").await;

    let (first_subscriber, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let mut first_events = first_subscriber.events();
    first_subscriber
        .subscribe_events()
        .await
        .expect("first subscription succeeds");
    fs::write(root_dir.join("first-subscriber.txt"), "one").unwrap();
    wait_for_index_changed(&mut first_events, root_id).await;
    drop(first_subscriber);
    drop(first_events);

    // With the subscriber gone a change must not stop the forwarder.
    fs::write(root_dir.join("no-subscriber.txt"), "two").unwrap();
    wait_until_listed(&desktop, root_id, "no-subscriber.txt").await;

    let (second_subscriber, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let mut second_events = second_subscriber.events();
    second_subscriber
        .subscribe_events()
        .await
        .expect("second subscription succeeds");
    fs::write(root_dir.join("second-subscriber.txt"), "three").unwrap();
    wait_for_index_changed(&mut second_events, root_id).await;
}

#[tokio::test]
async fn redirected_data_folder_is_refused_without_creating_a_database() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("elsewhere");
    fs::create_dir(&target).unwrap();
    let kept = target.join("keep.txt");
    fs::write(&kept, "unchanged").unwrap();
    let data_dir = temp.path().join("data");
    junction(&data_dir, &target);

    let status = wait_for_status(
        Command::new(nexusd_executable())
            .args(["--idle-seconds", "30"])
            .env("NEXUS_DATA_DIR", &data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn nexusd"),
    )
    .await;

    assert_eq!(
        status.code(),
        Some(i32::from(nexus_ipc::DATA_LOCATION_MISMATCH_EXIT_CODE))
    );
    assert!(
        !target.join("database").exists(),
        "the refused daemon must not create a database"
    );
    assert_eq!(fs::read_to_string(&kept).unwrap(), "unchanged");
    let logs = read_logs(&data_dir);
    assert!(logs.contains("data_location_mismatch"), "{logs}");
    assert!(!logs.contains(target.to_str().unwrap()), "{logs}");
}

#[tokio::test]
async fn redirected_database_file_is_refused_and_kept_unchanged() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    fs::create_dir(&data_dir).unwrap();
    let target = temp.path().join("elsewhere");
    fs::create_dir(&target).unwrap();
    let kept = target.join("nexus.db");
    fs::write(&kept, "keep this").unwrap();
    junction(&data_dir.join("database"), &target);

    let status = wait_for_status(
        Command::new(nexusd_executable())
            .args(["--idle-seconds", "30"])
            .env("NEXUS_DATA_DIR", &data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn nexusd"),
    )
    .await;
    assert_eq!(
        status.code(),
        Some(i32::from(nexus_ipc::DATA_LOCATION_MISMATCH_EXIT_CODE))
    );
    assert_eq!(fs::read_to_string(&kept).unwrap(), "keep this");

    // The same refusal applies when only the database name itself is a link.
    let data_dir = temp.path().join("data2");
    fs::create_dir_all(data_dir.join("database")).unwrap();
    junction(&data_dir.join("database").join("nexus.db"), &target);
    let status = wait_for_status(
        Command::new(nexusd_executable())
            .args(["--idle-seconds", "30"])
            .env("NEXUS_DATA_DIR", &data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn nexusd"),
    )
    .await;
    assert_eq!(
        status.code(),
        Some(i32::from(nexus_ipc::DATA_LOCATION_MISMATCH_EXIT_CODE))
    );
    assert_eq!(fs::read_to_string(&kept).unwrap(), "keep this");
    let logs = read_logs(&data_dir);
    assert!(logs.contains("data_location_mismatch"), "{logs}");
}

#[tokio::test]
async fn default_folder_and_other_path_spellings_start_normally() {
    // Default folder below LOCALAPPDATA, without NEXUS_DATA_DIR.
    let temp = tempfile::tempdir().unwrap();
    let local_app_data = temp.path().join("local");
    fs::create_dir(&local_app_data).unwrap();
    let default_data = local_app_data.join("NEXUS");
    let pipe_name = nexus_ipc::pipe_name_for_data_dir(None).unwrap();
    let exe = nexusd_executable();
    let child = Command::new(&exe)
        .args(["--idle-seconds", "1"])
        .env_remove("NEXUS_DATA_DIR")
        .env("LOCALAPPDATA", &local_app_data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn nexusd");
    let mut daemon = Daemon {
        child,
        data_dir: default_data.clone(),
        exe: exe.clone(),
        pipe_name,
    };
    let (client, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    assert!(default_data.join("database").join("nexus.db").is_file());
    drop(client);
    assert_eq!(daemon.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));

    // Custom folder given in another letter case.
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("DataFolder");
    fs::create_dir(&data_dir).unwrap();
    let lower = data_dir.to_str().unwrap().to_lowercase();
    let mut daemon = Daemon::spawn(Path::new(&lower), 1);
    let (client, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    assert!(data_dir.join("database").join("nexus.db").is_file());
    drop(client);
    assert_eq!(daemon.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));

    // The same folder with a verbatim prefix.
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("prefixed");
    let prefixed = format!(r"\\?\{}", data_dir.display());
    let pipe_name = nexus_ipc::pipe_name_for_data_dir(Some(Path::new(&prefixed))).unwrap();
    let child = Command::new(&exe)
        .args(["--idle-seconds", "1"])
        .env("NEXUS_DATA_DIR", &prefixed)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn nexusd");
    let mut daemon = Daemon {
        child,
        data_dir: data_dir.clone(),
        exe,
        pipe_name,
    };
    let (client, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    assert!(data_dir.join("database").join("nexus.db").is_file());
    drop(client);
    assert_eq!(daemon.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));
}

#[tokio::test]
async fn cli_operation_appears_in_history_with_cli_origin() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_dir = temp.path().join("root");
    fs::create_dir_all(root_dir.join("dest")).unwrap();
    fs::write(root_dir.join("source.txt"), "content").unwrap();

    let mut daemon = Daemon::spawn(&data_dir, 1);
    let (desktop, _) = daemon.connect_ready(ClientKind::Desktop, None).await;
    let root_id = add_root(&desktop, &root_dir).await;

    let (cli, hello) = daemon.connect_ready(ClientKind::Cli, None).await;
    assert_eq!(hello.principal, "user:cli");
    let response = cli
        .call(Request::FilesMove(FilesMoveParams {
            reason: None,
            targets: vec![PathRef::Root {
                root_id,
                rel_path: "source.txt".to_owned(),
            }],
            target_dir: PathRef::Root {
                root_id,
                rel_path: "dest".to_owned(),
            },
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .expect("CLI move succeeds");
    match response {
        Response::FilesMove(result) => {
            assert_eq!(result.status, OperationStatusDto::Succeeded);
        }
        other => panic!("wrong response: {other:?}"),
    }

    let history = desktop
        .call(Request::OpsHistory(OpsHistoryParams::default()))
        .await
        .expect("ops.history succeeds");
    let Response::OpsHistory(history) = history else {
        panic!("wrong response: {history:?}");
    };
    assert!(
        history
            .operations
            .iter()
            .any(|operation| operation.principal == "user:cli"),
        "Activity history must keep the CLI origin: {history:?}"
    );

    drop(cli);
    drop(desktop);
    assert_eq!(daemon.wait_for_exit(EXIT_TIMEOUT).await.code(), Some(0));
}
