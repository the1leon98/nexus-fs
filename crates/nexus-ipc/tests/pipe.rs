//! Integration tests for the named-pipe server and client (S6-01, SEC-20, SEC-21).

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]
// Unsafe is used only to set NEXUS_DATA_DIR in one test; see the // SAFETY comments there.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_ipc::{
    EventSource, Handler, PipeClient, PipeError, PipeServer, PipeServerConfig, PrincipalResolver,
    Request, RequestContext, ResolverFuture, Response, ResponseFuture, Transport, framing,
};
use nexus_protocol::{
    ClientHelloDto, ClientKind, ErrorCode, Event, NexusError, Principal, RootId,
    SessionHelloParams, SessionHelloResult, SessionId, StatusInfo, SystemStatusParams,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::ClientOptions;
use tokio::sync::broadcast;
use tokio::time::timeout;

struct TestEvents(broadcast::Sender<Event>);

impl EventSource for TestEvents {
    fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.subscribe()
    }
}

struct TestResolver;

impl PrincipalResolver for TestResolver {
    fn resolve<'a>(&'a self, hello: &'a SessionHelloParams) -> ResolverFuture<'a> {
        let result = match hello.client.kind {
            ClientKind::Desktop => Ok(Principal::UserDesktop),
            ClientKind::Cli => Ok(Principal::UserCli),
            ClientKind::Mcp => match hello.agent_profile.as_deref() {
                Some("coding-agent") => Ok(Principal::Agent("coding-agent".to_owned())),
                _ => Err(NexusError::new(
                    ErrorCode::PermissionDenied,
                    "The agent profile does not exist or is disabled",
                )),
            },
        };
        Box::pin(std::future::ready(result))
    }
}

struct TestHandler {
    seen: Mutex<Vec<(Principal, SessionId, String)>>,
    active: AtomicUsize,
    max_active: AtomicUsize,
}

impl TestHandler {
    fn new() -> Self {
        Self {
            seen: Mutex::new(Vec::new()),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
        }
    }
}

impl Handler for TestHandler {
    fn handle<'a>(&'a self, context: &'a RequestContext, request: Request) -> ResponseFuture<'a> {
        Box::pin(async move {
            self.seen.lock().unwrap().push((
                context.principal.clone(),
                context.session_id,
                context.client.name.clone(),
            ));
            match request {
                Request::SystemStatus(_) => {
                    let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
                    self.max_active.fetch_max(active, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    self.active.fetch_sub(1, Ordering::SeqCst);
                    Ok(Response::SystemStatus(StatusInfo {
                        server_version: "test-handler".to_owned(),
                        protocol_version: "1.0".to_owned(),
                        uptime_ms: 1,
                        roots_online: 0,
                        roots_total: 0,
                        index: None,
                        snapshots: None,
                        recovery: None,
                    }))
                }
                _ => Err(NexusError::new(
                    ErrorCode::NotFound,
                    "The test handler does not implement this method",
                )),
            }
        })
    }
}

fn hello_params(kind: ClientKind, name: &str, profile: Option<&str>) -> SessionHelloParams {
    SessionHelloParams {
        protocol_version: "1.0".to_owned(),
        client: ClientHelloDto {
            kind,
            name: name.to_owned(),
            version: "0.1.0".to_owned(),
            display: None,
        },
        agent_profile: profile.map(str::to_owned),
    }
}

fn config(data_dir: &Path, hello_timeout: Duration) -> PipeServerConfig {
    PipeServerConfig {
        data_dir: Some(data_dir.to_path_buf()),
        server_version: "1.2.3-test".to_owned(),
        hello_timeout,
        event_buffer: 64,
    }
}

async fn start_server(
    config: PipeServerConfig,
) -> (PipeServer, Arc<TestHandler>, broadcast::Sender<Event>) {
    let handler = Arc::new(TestHandler::new());
    let (event_tx, _) = broadcast::channel(64);
    let events = Arc::new(TestEvents(event_tx.clone()));
    let server = PipeServer::bind(config, handler.clone(), Arc::new(TestResolver), events)
        .await
        .expect("pipe server binds");
    (server, handler, event_tx)
}

fn current_exe() -> PathBuf {
    std::env::current_exe().expect("current exe")
}

fn hello_result(response: Result<Response, NexusError>) -> SessionHelloResult {
    match response.expect("hello succeeds") {
        Response::SessionHello(result) => result,
        other => panic!("wrong response: {other:?}"),
    }
}

async fn raw_client(pipe_name: &str) -> tokio::net::windows::named_pipe::NamedPipeClient {
    ClientOptions::new().open(pipe_name).expect("open raw pipe")
}

#[tokio::test]
async fn roundtrip_parallel_requests_and_events() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, handler, event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let client = PipeClient::connect_to(server.pipe_name(), &current_exe())
        .await
        .expect("client connects");

    let hello = hello_result(
        client
            .call(Request::SessionHello(hello_params(
                ClientKind::Desktop,
                "nexus-desktop",
                None,
            )))
            .await,
    );
    assert_eq!(hello.principal, "user:desktop");
    assert_eq!(hello.server_version, "1.2.3-test");
    assert_eq!(hello.protocol_version, "1.0");
    assert!(
        hello
            .capabilities
            .iter()
            .any(|item| item == "session.hello")
    );
    assert!(
        hello
            .capabilities
            .iter()
            .any(|item| item == "system.status")
    );
    assert!(
        hello
            .capabilities
            .iter()
            .any(|item| item == "events.subscribe")
    );

    let (first, second, third) = tokio::join!(
        client.call(Request::SystemStatus(SystemStatusParams {})),
        client.call(Request::SystemStatus(SystemStatusParams {})),
        client.call(Request::SystemStatus(SystemStatusParams {})),
    );
    for response in [first, second, third] {
        match response.expect("status succeeds") {
            Response::SystemStatus(info) => assert_eq!(info.server_version, "test-handler"),
            other => panic!("wrong response: {other:?}"),
        }
    }
    assert!(
        handler.max_active.load(Ordering::SeqCst) >= 2,
        "requests on one connection must run in parallel"
    );
    let error = client
        .call(Request::RootsList(Default::default()))
        .await
        .expect_err("the test handler rejects unknown methods");
    assert_eq!(error.code, ErrorCode::NotFound);

    let mut events = client.events();
    client.subscribe_events().await.expect("subscribe succeeds");
    let event = Event::IndexChanged {
        root_id: RootId::new(),
        rel_path: "docs".to_owned(),
    };
    event_tx.send(event.clone()).expect("send event");
    let received = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("event timeout")
        .expect("event channel open");
    assert_eq!(received, event);

    {
        let seen = handler.seen.lock().unwrap();
        assert!(!seen.is_empty());
        for (principal, session_id, client_name) in seen.iter() {
            assert_eq!(principal, &Principal::UserDesktop);
            assert_eq!(session_id, &hello.session_id);
            assert_eq!(client_name, "nexus-desktop");
        }
    }

    drop(client);
    server.shutdown().await;
}

#[tokio::test]
async fn second_server_with_the_same_name_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let server_config = config(temp.path(), Duration::from_secs(2));
    let (server, _handler, _event_tx) = start_server(server_config.clone()).await;

    let handler = Arc::new(TestHandler::new());
    let (event_tx, _) = broadcast::channel(8);
    let second = PipeServer::bind(
        server_config,
        handler,
        Arc::new(TestResolver),
        Arc::new(TestEvents(event_tx)),
    )
    .await;
    let error = match second {
        Ok(server) => {
            server.shutdown().await;
            panic!("a second server with the same pipe name must be rejected (SEC-21)");
        }
        Err(error) => error,
    };
    assert!(
        matches!(error, PipeError::Windows(_) | PipeError::Io(_)),
        "{error:?}"
    );
    assert!(error.is_pipe_occupied(), "{error:?}");
    if let PipeError::Io(io_error) = &error {
        assert_eq!(io_error.raw_os_error(), Some(5), "{io_error:?}");
    }

    server.shutdown().await;
}

#[tokio::test]
async fn active_connections_counts_open_clients() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    assert_eq!(server.active_connections(), 0);

    let client = PipeClient::connect_to(server.pipe_name(), &current_exe())
        .await
        .expect("client connects");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while server.active_connections() != 1 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(server.active_connections(), 1);

    drop(client);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while server.active_connections() != 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(server.active_connections(), 0);

    server.shutdown().await;
}

#[tokio::test]
async fn oversized_message_closes_the_connection_without_allocation() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let mut raw = raw_client(server.pipe_name()).await;
    let oversized = framing::MAX_MESSAGE_SIZE + 1;
    raw.write_all(&oversized.to_le_bytes())
        .await
        .expect("write length header");
    raw.flush().await.expect("flush");

    let mut buffer = [0_u8; 1];
    let read = timeout(Duration::from_secs(2), raw.read(&mut buffer))
        .await
        .expect("server closes in time")
        .expect("read result");
    assert_eq!(read, 0, "the server must close the connection");

    server.shutdown().await;
}

#[tokio::test]
async fn missing_hello_times_out_and_closes_the_connection() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_millis(150))).await;
    let mut raw = raw_client(server.pipe_name()).await;
    let mut buffer = [0_u8; 1];
    let read = timeout(Duration::from_secs(2), raw.read(&mut buffer))
        .await
        .expect("server closes after the hello time limit")
        .expect("read result");
    assert_eq!(read, 0);
    server.shutdown().await;
}

#[tokio::test]
async fn late_hello_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_millis(120))).await;
    let client = PipeClient::connect_to(server.pipe_name(), &current_exe())
        .await
        .expect("client connects");
    tokio::time::sleep(Duration::from_millis(350)).await;
    let result = timeout(
        Duration::from_secs(2),
        client.call(Request::SessionHello(hello_params(
            ClientKind::Desktop,
            "nexus-desktop",
            None,
        ))),
    )
    .await
    .expect("the late hello call must not hang");
    let error = result.expect_err("a late hello must be rejected");
    assert_eq!(error.code, ErrorCode::IoError);
    drop(client);
    server.shutdown().await;
}

#[tokio::test]
async fn request_before_hello_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let mut raw = raw_client(server.pipe_name()).await;
    let request = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "system.status",
        "params": {}
    }))
    .expect("serialize request");
    framing::write_frame(&mut raw, &request)
        .await
        .expect("write request");
    let response = timeout(Duration::from_secs(2), framing::read_frame(&mut raw))
        .await
        .expect("response timeout")
        .expect("frame read")
        .expect("frame present");
    let value: Value = serde_json::from_slice(&response).expect("parse response");
    assert_eq!(value["id"], 7);
    assert_eq!(value["error"]["data"]["nexus_code"], "INVALID_ARGUMENT");
    server.shutdown().await;
}

#[tokio::test]
async fn unknown_field_in_hello_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let mut raw = raw_client(server.pipe_name()).await;
    let hello = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "session.hello",
        "params": {
            "protocol_version": "1.0",
            "client": {
                "kind": "mcp",
                "name": "nexus-mcp",
                "version": "0.1.0"
            },
            "agent_profile": "coding-agent",
            "principal": "user:desktop"
        }
    }))
    .expect("serialize hello");
    framing::write_frame(&mut raw, &hello)
        .await
        .expect("write hello");
    let response = timeout(Duration::from_secs(2), framing::read_frame(&mut raw))
        .await
        .expect("response timeout")
        .expect("frame read")
        .expect("frame present");
    let value: Value = serde_json::from_slice(&response).expect("parse response");
    assert_eq!(value["id"], 3);
    assert_eq!(value["error"]["data"]["nexus_code"], "INVALID_ARGUMENT");
    assert!(
        value["error"]["data"].get("details").is_none(),
        "unknown field rejection must not echo secrets or caller context"
    );
    server.shutdown().await;
}

#[tokio::test]
async fn wrong_expected_server_path_is_rejected_and_case_is_ignored() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let wrong = std::env::temp_dir().join("definitely-not-nexusd.exe");
    let error = PipeClient::connect_to(server.pipe_name(), &wrong)
        .await
        .expect_err("a wrong server executable must be rejected");
    assert!(
        matches!(error, PipeError::UnexpectedServer { .. }),
        "{error:?}"
    );

    let exe = current_exe();
    let upper = PathBuf::from(exe.to_string_lossy().to_uppercase());
    let client = PipeClient::connect_to(server.pipe_name(), &upper)
        .await
        .expect("expected path comparison ignores case");
    let hello = hello_result(
        client
            .call(Request::SessionHello(hello_params(
                ClientKind::Cli,
                "nexus-cli",
                None,
            )))
            .await,
    );
    assert_eq!(hello.principal, "user:cli");
    assert!(
        client
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await
            .is_ok()
    );
    {
        let seen = handler.seen.lock().unwrap();
        assert_eq!(seen[0].0, Principal::UserCli);
    }
    drop(client);
    server.shutdown().await;
}

#[tokio::test]
async fn mcp_hello_resolves_agent_principal_and_never_a_user() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let client = PipeClient::connect_to(server.pipe_name(), &current_exe())
        .await
        .expect("client connects");
    let hello = hello_result(
        client
            .call(Request::SessionHello(hello_params(
                ClientKind::Mcp,
                "nexus-mcp",
                Some("coding-agent"),
            )))
            .await,
    );
    assert_eq!(hello.principal, "agent:coding-agent");
    assert!(
        client
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await
            .is_ok()
    );
    {
        let seen = handler.seen.lock().unwrap();
        assert_eq!(seen[0].0, Principal::Agent("coding-agent".to_owned()));
    }
    drop(client);

    let rejected = PipeClient::connect_to(server.pipe_name(), &current_exe())
        .await
        .expect("second client connects");
    let error = rejected
        .call(Request::SessionHello(hello_params(
            ClientKind::Mcp,
            "nexus-mcp",
            None,
        )))
        .await
        .expect_err("an MCP client without a profile is rejected");
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    drop(rejected);
    server.shutdown().await;
}

#[tokio::test]
async fn deeply_nested_json_is_rejected_and_the_connection_stays_usable() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let mut raw = raw_client(server.pipe_name()).await;

    let hello = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "session.hello",
        "params": {
            "protocol_version": "1.0",
            "client": {
                "kind": "desktop",
                "name": "nested-json-test",
                "version": "0.1.0"
            }
        }
    }))
    .expect("serialize hello");
    framing::write_frame(&mut raw, &hello)
        .await
        .expect("write hello");
    let response = timeout(Duration::from_secs(2), framing::read_frame(&mut raw))
        .await
        .expect("hello response timeout")
        .expect("hello frame read")
        .expect("hello frame present");
    let value: Value = serde_json::from_slice(&response).expect("parse hello response");
    assert_eq!(value["id"], 1);
    assert!(value.get("result").is_some(), "{value}");

    let depth = 50_000;
    let mut nested = Vec::with_capacity(64 + depth * 2);
    nested.extend_from_slice(br#"{"jsonrpc":"2.0","id":9,"method":"system.status","params":"#);
    nested.extend(std::iter::repeat_n(b'[', depth));
    nested.extend(std::iter::repeat_n(b']', depth));
    nested.push(b'}');
    framing::write_frame(&mut raw, &nested)
        .await
        .expect("write nested request");
    let response = timeout(Duration::from_secs(2), framing::read_frame(&mut raw))
        .await
        .expect("error response timeout")
        .expect("error frame read")
        .expect("error frame present");
    let value: Value = serde_json::from_slice(&response).expect("parse error response");
    assert_eq!(value["error"]["data"]["nexus_code"], "INVALID_ARGUMENT");

    let request = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "system.status",
        "params": {}
    }))
    .expect("serialize status request");
    framing::write_frame(&mut raw, &request)
        .await
        .expect("write status request");
    let response = timeout(Duration::from_secs(2), framing::read_frame(&mut raw))
        .await
        .expect("status response timeout")
        .expect("status frame read")
        .expect("status frame present");
    let value: Value = serde_json::from_slice(&response).expect("parse status response");
    assert_eq!(value["id"], 10);
    assert_eq!(value["result"]["server_version"], "test-handler");

    drop(raw);
    server.shutdown().await;
}

struct EnvGuard {
    previous: Option<std::ffi::OsString>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: this integration test is the only test in this binary that touches
        // NEXUS_DATA_DIR and restores the previous value before other work continues.
        unsafe {
            match &self.previous {
                Some(value) => std::env::set_var("NEXUS_DATA_DIR", value),
                None => std::env::remove_var("NEXUS_DATA_DIR"),
            }
        }
    }
}

#[tokio::test]
async fn connect_uses_env_data_dir_and_verifies_server_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let previous = std::env::var_os("NEXUS_DATA_DIR");
    let _guard = EnvGuard { previous };
    // SAFETY: only this test in this binary reads or writes NEXUS_DATA_DIR.
    unsafe { std::env::set_var("NEXUS_DATA_DIR", temp.path()) };

    let (server, _handler, _event_tx) =
        start_server(config(temp.path(), Duration::from_secs(2))).await;
    let client = PipeClient::connect(&current_exe())
        .await
        .expect("default connect uses NEXUS_DATA_DIR");
    let hello = hello_result(
        client
            .call(Request::SessionHello(hello_params(
                ClientKind::Cli,
                "nexus-cli",
                None,
            )))
            .await,
    );
    assert_eq!(hello.principal, "user:cli");
    drop(client);
    server.shutdown().await;
}
