//! SEC-23 part 2: `ai.providers.test` never leaks the secret in logs, answers or audit (S7-02).
//!
//! Uses a mock server on 127.0.0.1 and `MemorySecretStore`; no real Credential Manager entry and
//! no foreign host is touched.

#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_core::{Core, CoreConfig, MemorySecretStore, Principal, RequestContext, SecretStore};
use nexus_ipc::nexus_protocol::{
    AiProviderKindDto, AiProviderLocalityDto, AiProvidersAddParams, AiProvidersSetSecretParams,
    AiProvidersTestParams, ClientHelloDto, ClientKind, Event, Request, Response,
    SessionHelloParams,
};
use nexus_ipc::{
    EventSource, Handler, PipeClient, PipeServer, PipeServerConfig, PrincipalResolver,
    ResolverFuture, ResponseFuture, Transport,
};
use sqlx::Connection;
use sqlx::sqlite::SqliteConnectOptions;
use tokio::sync::broadcast;

const SECRET: &str = "sk-test-NEXUS-DO-NOT-LOG";

#[derive(Clone)]
struct CoreHandler(Arc<Core>);

impl Handler for CoreHandler {
    fn handle<'a>(&'a self, context: &'a RequestContext, request: Request) -> ResponseFuture<'a> {
        Box::pin(self.0.handle(context, request))
    }
}

struct TestResolver;

impl PrincipalResolver for TestResolver {
    fn resolve<'a>(&'a self, hello: &'a SessionHelloParams) -> ResolverFuture<'a> {
        let principal = match hello.client.kind {
            ClientKind::Desktop => Ok(Principal::UserDesktop),
            ClientKind::Cli => Ok(Principal::UserCli),
            ClientKind::Mcp => Err(nexus_ipc::NexusError::new(
                nexus_ipc::ErrorCode::PermissionDenied,
                "the test resolver has no agent profiles",
            )),
        };
        Box::pin(std::future::ready(principal))
    }
}

struct TestEvents(broadcast::Sender<Event>);

impl EventSource for TestEvents {
    fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.subscribe()
    }
}

struct MockState {
    fail: AtomicBool,
    requests: Mutex<Vec<(String, Option<String>)>>,
}

struct MockServer {
    url: String,
    state: Arc<MockState>,
}

fn spawn_mock() -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let state = Arc::new(MockState {
        fail: AtomicBool::new(false),
        requests: Mutex::new(Vec::new()),
    });
    let thread_state = Arc::clone(&state);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            if let Some((path, auth)) = read_request(&mut stream) {
                thread_state.requests.lock().unwrap().push((path, auth));
            }
            let (status, reason, body) = if thread_state.fail.load(Ordering::SeqCst) {
                (401, "Unauthorized", format!("rejected key {SECRET}"))
            } else {
                (
                    200,
                    "OK",
                    r#"{"data":[{"id":"llama3"},{"id":"qwen2.5"}]}"#.to_owned(),
                )
            };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    MockServer {
        url: format!("http://{addr}"),
        state,
    }
}

fn read_request(stream: &mut TcpStream) -> Option<(String, Option<String>)> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buffer = Vec::new();
    let mut temp = [0_u8; 512];
    let header_end = loop {
        let read = stream.read(&mut temp).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&temp[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end - 4]).to_string();
    let mut lines = head.split("\r\n");
    let path = lines.next()?.split_whitespace().nth(1)?.to_owned();
    let mut authorization = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("authorization")
        {
            authorization = Some(value.trim().to_owned());
        }
    }
    Some((path, authorization))
}

fn read_logs(data_dir: &Path) -> String {
    let logs_dir = data_dir.join("logs");
    let mut text = String::new();
    if let Ok(entries) = std::fs::read_dir(&logs_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && let Ok(content) = std::fs::read_to_string(&path)
            {
                text.push_str(&content);
            }
        }
    }
    text
}

async fn open_database(data_dir: &Path) -> sqlx::SqliteConnection {
    let options = SqliteConnectOptions::new()
        .filename(data_dir.join("database").join("nexus.db"))
        .create_if_missing(false)
        .busy_timeout(Duration::from_secs(5));
    sqlx::SqliteConnection::connect_with(&options)
        .await
        .unwrap()
}

#[tokio::test]
async fn sec23_provider_test_leaks_no_secret_in_logs_answers_or_audit() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    std::fs::create_dir_all(data_dir.join("logs")).unwrap();

    let appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("nexusd.log")
        .filename_suffix("")
        .build(data_dir.join("logs"))
        .unwrap();
    let (writer, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init()
        .unwrap();

    let mock = spawn_mock();
    let store = Arc::new(MemorySecretStore::new());
    let secrets: Arc<dyn SecretStore> = store.clone();
    let core = Arc::new(
        Core::start(CoreConfig::new("0.1.0-test", &data_dir), secrets)
            .await
            .unwrap(),
    );
    let handler: Arc<dyn Handler> = Arc::new(CoreHandler(Arc::clone(&core)));
    let (event_tx, _) = broadcast::channel(16);
    let events: Arc<dyn EventSource> = Arc::new(TestEvents(event_tx));
    let config = PipeServerConfig {
        data_dir: Some(data_dir.clone()),
        server_version: "0.1.0-test".to_owned(),
        ..PipeServerConfig::default()
    };
    let server = PipeServer::bind(config, handler, Arc::new(TestResolver), events)
        .await
        .unwrap();
    let exe = std::env::current_exe().unwrap();
    let client = PipeClient::connect_to(server.pipe_name(), &exe)
        .await
        .unwrap();
    client
        .call(Request::SessionHello(SessionHelloParams {
            protocol_version: "1.0".to_owned(),
            client: ClientHelloDto {
                kind: ClientKind::Desktop,
                name: "sec23-test".to_owned(),
                version: "0.0.0-test".to_owned(),
                display: None,
            },
            agent_profile: None,
        }))
        .await
        .unwrap();

    let add = client
        .call(Request::AiProvidersAdd(AiProvidersAddParams {
            provider_id: "local-mock".to_owned(),
            kind: AiProviderKindDto::OpenAiCompatible,
            display_name: "Mock".to_owned(),
            base_url: mock.url.clone(),
            default_model: "llama3".to_owned(),
            locality: AiProviderLocalityDto::Local,
            allow_file_content: Some(false),
            enabled: Some(true),
        }))
        .await
        .unwrap();
    let set_secret = client
        .call(Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: "local-mock".to_owned(),
            secret: SECRET.to_owned(),
        }))
        .await
        .unwrap();

    let mut answers = vec![
        serde_json::to_string(&add).unwrap(),
        serde_json::to_string(&set_secret).unwrap(),
    ];
    let success = client
        .call(Request::AiProvidersTest(AiProvidersTestParams {
            provider_id: "local-mock".to_owned(),
        }))
        .await
        .unwrap();
    match &success {
        Response::AiProvidersTest(result) => {
            assert!(result.ok);
            assert_eq!(
                result.models,
                vec!["llama3".to_owned(), "qwen2.5".to_owned()]
            );
        }
        other => panic!("wrong response: {other:?}"),
    }
    answers.push(serde_json::to_string(&success).unwrap());

    mock.state.fail.store(true, Ordering::SeqCst);
    let failure = client
        .call(Request::AiProvidersTest(AiProvidersTestParams {
            provider_id: "local-mock".to_owned(),
        }))
        .await
        .unwrap_err();
    assert_eq!(failure.code, nexus_ipc::ErrorCode::PermissionDenied);
    assert_eq!(failure.details.as_ref().unwrap()["reason"], "provider_auth");
    let failure_text = serde_json::to_string(&failure).unwrap();
    assert!(!failure_text.contains(SECRET), "{failure_text}");
    answers.push(failure_text);

    let requests = mock.state.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    for (path, auth) in &requests {
        assert_eq!(path, "/v1/models");
        assert_eq!(auth.as_deref(), Some(format!("Bearer {SECRET}").as_str()));
    }
    for answer in &answers {
        assert!(
            !answer.contains(SECRET),
            "answer leaked the secret: {answer}"
        );
    }

    let mut conn = open_database(&data_dir).await;
    let rows: Vec<(Option<String>,)> =
        sqlx::query_as("SELECT details_json FROM audit_events WHERE event_type = 'provider_used'")
            .fetch_all(&mut conn)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2);
    for (details,) in &rows {
        let details = details.as_deref().unwrap_or("");
        assert!(
            !details.contains(SECRET),
            "audit leaked the secret: {details}"
        );
    }
    conn.close().await.unwrap();

    drop(client);
    server.shutdown().await;
    core.shutdown().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(guard);

    let logs = read_logs(&data_dir);
    assert!(logs.contains("ai.providers.test"), "{logs}");
    assert!(logs.contains("[redacted]"), "{logs}");
    assert!(!logs.contains(SECRET), "log file leaked the secret: {logs}");
    temp.close().unwrap();
}
