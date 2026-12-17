//! S7-03 log/audit test: chat message text and file contents never reach the log or audit.
//!
//! Uses a mock server on `127.0.0.1`, `MemorySecretStore` and the real pipe logging path.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_core::{Core, CoreConfig, MemorySecretStore, Principal, RequestContext, SecretStore};
use nexus_ipc::nexus_protocol::{
    AiChatMessageDto, AiChatParams, AiContextFileRef, AiPrepareContextParams, AiProviderKindDto,
    AiProviderLocalityDto, AiProvidersAddParams, AiProvidersSetSecretParams, ClientHelloDto,
    ClientKind, Event, Request, Response, RootId, RootsAddParams, RootsUpdateParams,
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
const FILE_MARKER: &str = "FILE-MARKER-PIPE-DO-NOT-LOG-4a6b";
const CHAT_MARKER: &str = "CHAT-MARKER-PIPE-DO-NOT-LOG-9e1f";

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

struct MockServer {
    url: String,
    connections: Arc<AtomicUsize>,
    bodies: Arc<Mutex<Vec<String>>>,
}

fn spawn_mock() -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let connections = Arc::new(AtomicUsize::new(0));
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let thread_connections = Arc::clone(&connections);
    let thread_bodies = Arc::clone(&bodies);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            thread_connections.fetch_add(1, Ordering::SeqCst);
            if let Some((method, path, body)) = read_request(&mut stream) {
                thread_bodies.lock().unwrap().push(body);
                if method == "POST" && path == "/v1/chat/completions" {
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                    );
                    let _ = stream.write_all(
                        b"data: {\"choices\":[{\"delta\":{\"content\":\"logged-safe\"}}]}\n\n",
                    );
                    let _ = stream.write_all(b"data: [DONE]\n\n");
                    let _ = stream.flush();
                } else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        }
    });
    MockServer {
        url: format!("http://{addr}"),
        connections,
        bodies,
    }
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String, String)> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buffer = Vec::new();
    let mut temp = [0_u8; 2048];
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
    let mut request_line = lines.next()?.split_whitespace();
    let method = request_line.next()?.to_owned();
    let path = request_line.next()?.to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut temp).ok()?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&temp[..read]);
    }
    body.truncate(content_length);
    Some((method, path, String::from_utf8_lossy(&body).into_owned()))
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
async fn chat_messages_and_file_contents_never_reach_log_or_audit() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let root_folder = temp.path().join("root");
    std::fs::create_dir_all(&root_folder).unwrap();
    std::fs::write(root_folder.join("notes.txt"), FILE_MARKER).unwrap();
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
    let (event_tx, _) = broadcast::channel(64);
    let events: Arc<dyn EventSource> = Arc::new(TestEvents(event_tx.clone()));
    let forward_core = Arc::clone(&core);
    let forward = tokio::spawn(async move {
        let mut receiver = forward_core.subscribe();
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    let _ = event_tx.send(event);
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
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
                name: "sec22-chat-test".to_owned(),
                version: "0.0.0-test".to_owned(),
                display: None,
            },
            agent_profile: None,
        }))
        .await
        .unwrap();

    let root = client
        .call(Request::RootsAdd(RootsAddParams {
            path: root_folder.to_str().unwrap().to_owned(),
            display_name: Some("Root".to_owned()),
        }))
        .await
        .unwrap();
    let Response::RootsAdd(root) = root else {
        panic!("wrong response: {root:?}");
    };
    let root_id: RootId = root.root_id;
    client
        .call(Request::AiProvidersAdd(AiProvidersAddParams {
            provider_id: "cloud-mock".to_owned(),
            kind: AiProviderKindDto::OpenAiCompatible,
            display_name: "Mock".to_owned(),
            base_url: mock.url.clone(),
            default_model: "llama3".to_owned(),
            locality: AiProviderLocalityDto::Cloud,
            allow_file_content: Some(true),
            enabled: Some(true),
        }))
        .await
        .unwrap();
    client
        .call(Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: "cloud-mock".to_owned(),
            secret: SECRET.to_owned(),
        }))
        .await
        .unwrap();
    client
        .call(Request::RootsUpdate(RootsUpdateParams {
            root_id,
            display_name: "Root".to_owned(),
            ai_cloud_allowed: Some(true),
        }))
        .await
        .unwrap();
    let preview = client
        .call(Request::AiPrepareContext(AiPrepareContextParams {
            provider_id: "cloud-mock".to_owned(),
            files: vec![AiContextFileRef {
                root_id,
                path: "notes.txt".to_owned(),
            }],
        }))
        .await
        .unwrap();
    let Response::AiPrepareContext(preview) = preview else {
        panic!("wrong response: {preview:?}");
    };
    assert!(
        !serde_json::to_string(&preview)
            .unwrap()
            .contains(FILE_MARKER)
    );

    let mut event_receiver = client.events();
    client.subscribe_events().await.unwrap();
    let answer = client
        .call(Request::AiChat(AiChatParams {
            request_id: "req-log".to_owned(),
            provider_id: "cloud-mock".to_owned(),
            model: "llama3".to_owned(),
            messages: vec![AiChatMessageDto {
                role: "user".to_owned(),
                content: format!("User question with {CHAT_MARKER}"),
            }],
            context_id: Some(preview.context_id.clone()),
            confirmed: true,
        }))
        .await
        .unwrap();
    let answer_text = serde_json::to_string(&answer).unwrap();
    assert!(!answer_text.contains(CHAT_MARKER));
    assert!(!answer_text.contains(FILE_MARKER));

    let mut events_seen = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let event = tokio::time::timeout_at(deadline, event_receiver.recv())
            .await
            .unwrap()
            .unwrap();
        let done = matches!(&event, Event::AiDone { request_id, .. } if request_id == "req-log");
        let failed = matches!(&event, Event::AiError { request_id, .. } if request_id == "req-log");
        events_seen.push(event);
        if done {
            break;
        }
        assert!(!failed, "chat failed: {events_seen:?}");
    }
    assert!(
        events_seen
            .iter()
            .any(|event| matches!(event, Event::AiChunk { delta, .. } if delta == "logged-safe"))
    );

    assert_eq!(mock.connections.load(Ordering::SeqCst), 1);
    let bodies = mock.bodies.lock().unwrap().clone();
    assert_eq!(bodies.len(), 1);
    assert!(bodies[0].contains(FILE_MARKER));
    assert!(bodies[0].contains(CHAT_MARKER));
    assert!(!bodies[0].contains(SECRET));

    let mut conn = open_database(&data_dir).await;
    let rows: Vec<(String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT event_type, target, details_json FROM audit_events")
            .fetch_all(&mut conn)
            .await
            .unwrap();
    conn.close().await.unwrap();
    assert!(
        rows.iter().any(|(event_type, target, _)| {
            event_type == "cloud_transfer" && target.as_deref() == Some("cloud-mock")
        }),
        "missing cloud_transfer audit: {rows:?}"
    );
    for (event_type, target, details) in &rows {
        for part in [
            event_type.as_str(),
            target.as_deref().unwrap_or(""),
            details.as_deref().unwrap_or(""),
        ] {
            assert!(
                !part.contains(FILE_MARKER),
                "audit leaked file content: {part}"
            );
            assert!(
                !part.contains(CHAT_MARKER),
                "audit leaked chat text: {part}"
            );
            assert!(!part.contains(SECRET), "audit leaked the secret: {part}");
        }
    }

    drop(client);
    server.shutdown().await;
    core.shutdown().await;
    forward.abort();
    tokio::time::sleep(Duration::from_millis(80)).await;
    drop(guard);

    let logs = read_logs(&data_dir);
    assert!(logs.contains("ai.chat"), "{logs}");
    assert!(logs.contains("ai.prepare_context"), "{logs}");
    assert!(logs.contains("[redacted]"), "{logs}");
    assert!(!logs.contains(CHAT_MARKER), "log leaked chat text: {logs}");
    assert!(
        !logs.contains(FILE_MARKER),
        "log leaked file content: {logs}"
    );
    assert!(!logs.contains(SECRET), "log leaked the secret: {logs}");
    temp.close().unwrap();
}
