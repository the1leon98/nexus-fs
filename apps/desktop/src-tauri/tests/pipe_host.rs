//! Integration tests for the desktop host adapter against a real `nexusd` process (S6-03).
//!
//! The test spawns `nexusd.exe` with `NEXUS_DATA_DIR`, connects through `connect_or_spawn_at`
//! (the server executable check stays active) and drives `handle_request`, the same function the
//! Tauri command `nexus_call` uses.

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_desktop_lib::{HostClient, SERVICE_UNREACHABLE_MESSAGE, handle_request};
use nexus_ipc::{PipeClient, Transport, pipe_name_for_data_dir};
use nexus_protocol::{
    ClientHelloDto, ClientKind, Request, Response, SessionHelloParams, SettingValue,
    SettingsGetParams,
};
use serde_json::json;

struct EnvGuard {
    previous: Option<OsString>,
}

impl EnvGuard {
    fn set(data_dir: &Path) -> Self {
        let previous = std::env::var_os("NEXUS_DATA_DIR");
        // SAFETY: this integration test binary contains exactly one test and no other code reads
        // or writes NEXUS_DATA_DIR while the guard is active.
        unsafe { std::env::set_var("NEXUS_DATA_DIR", data_dir) };
        Self { previous }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: see EnvGuard::set; the guard restores the value before the binary exits.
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

struct Daemon {
    child: Child,
}

impl Daemon {
    fn spawn(exe: &Path, data_dir: &Path) -> Self {
        let child = Command::new(exe)
            .args(["--idle-seconds", "60"])
            .env("NEXUS_DATA_DIR", data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn nexusd");
        Self { child }
    }

    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop();
    }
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

async fn desktop_client(pipe_name: &str, exe: &Path) -> PipeClient {
    let client = PipeClient::connect_to(pipe_name, exe)
        .await
        .expect("connect to nexusd");
    let hello = client
        .call(Request::SessionHello(SessionHelloParams {
            protocol_version: "1.0".to_owned(),
            client: ClientHelloDto {
                kind: ClientKind::Desktop,
                name: "nexus-test".to_owned(),
                version: "0.0.0-test".to_owned(),
                display: None,
            },
            agent_profile: None,
        }))
        .await
        .expect("session.hello succeeds");
    assert!(matches!(hello, Response::SessionHello(_)));
    client
}

#[tokio::test]
async fn host_adapter_calls_nexusd_and_retries_only_reads_after_a_disconnect() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_dir = temp.path().join("root");
    std::fs::create_dir(&root_dir).unwrap();
    std::fs::write(root_dir.join("hello.txt"), "hello from the pipe").unwrap();
    let exe = nexusd_executable();
    let _env = EnvGuard::set(&data_dir);

    let mut first = Daemon::spawn(&exe, &data_dir);
    let _pipe = wait_for_pipe(&data_dir, &exe).await;
    let host = Arc::new(HostClient::connect_at(&exe).await.unwrap());

    // The host adapter answers `system.status` through the pipe.
    let response = handle_request(
        Arc::clone(&host),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "system.status", "params": {} }),
    )
    .await;
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["protocol_version"], "1.0");
    assert!(response.get("error").is_none(), "{response}");

    // A read request with real data: add a root and list its files through the host.
    let response = handle_request(
        Arc::clone(&host),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "roots.add",
            "params": { "path": root_dir.to_string_lossy() }
        }),
    )
    .await;
    assert!(response.get("error").is_none(), "{response}");
    let root_id = response["result"]["root_id"].as_str().unwrap().to_owned();

    let response = handle_request(
        Arc::clone(&host),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "files.list",
            "params": { "root_id": root_id, "rel_path": "" }
        }),
    )
    .await;
    assert!(response.get("error").is_none(), "{response}");
    let items = response["result"]["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|item| item["name"].as_str() == Some("hello.txt")),
        "{response}"
    );

    // The daemon shuts down (for example on idle). A read request reconnects and is retried once.
    first.stop();
    let mut second = Daemon::spawn(&exe, &data_dir);
    let _pipe = wait_for_pipe(&data_dir, &exe).await;
    let response = handle_request(
        Arc::clone(&host),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "system.status", "params": {} }),
    )
    .await;
    assert!(response.get("error").is_none(), "{response}");
    assert_eq!(response["result"]["protocol_version"], "1.0");

    // A write request after a disconnect is never retried automatically.
    second.stop();
    let mut third = Daemon::spawn(&exe, &data_dir);
    let pipe = wait_for_pipe(&data_dir, &exe).await;
    let response = handle_request(
        Arc::clone(&host),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "settings.set",
            "params": { "key": "user.display_name", "value": "Retried Write" }
        }),
    )
    .await;
    assert_eq!(response["id"], 5);
    assert_eq!(response["error"]["message"], SERVICE_UNREACHABLE_MESSAGE);

    // The replacement daemon never received the write.
    let verifier = desktop_client(&pipe, &exe).await;
    let response = verifier
        .call(Request::SettingsGet(SettingsGetParams {
            keys: Some(vec!["user.display_name".to_owned()]),
        }))
        .await
        .unwrap();
    match response {
        Response::SettingsGet(result) => {
            assert_eq!(
                result.settings[0].value,
                SettingValue::Text(String::new()),
                "the write request must not have been retried"
            );
        }
        other => panic!("unexpected response: {other:?}"),
    }
    drop(verifier);
    third.stop();
}
