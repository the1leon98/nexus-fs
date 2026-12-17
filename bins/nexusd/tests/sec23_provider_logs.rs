//! SEC-23 part 1 over the real pipe logging path with an in-memory secret store (S7-01).
//!
//! No real Credential Manager entry is touched: the test starts a pipe server in its own
//! process with `MemorySecretStore` and checks that the log file never contains the placeholder.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nexus_core::{Core, CoreConfig, MemorySecretStore, Principal, RequestContext, SecretStore};
use nexus_ipc::nexus_protocol::{
    AiProviderKindDto, AiProviderLocalityDto, AiProvidersAddParams, AiProvidersListParams,
    AiProvidersRemoveParams, AiProvidersSetSecretParams, AiProvidersUpdateParams, ClientHelloDto,
    ClientKind, Event, Request, Response, SessionHelloParams,
};
use nexus_ipc::{
    EventSource, Handler, PipeClient, PipeServer, PipeServerConfig, PrincipalResolver,
    ResolverFuture, ResponseFuture, Transport,
};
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

#[tokio::test]
async fn sec23_set_secret_is_redacted_in_the_log_file() {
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
    let hello = client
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
    assert!(matches!(hello, Response::SessionHello(_)));

    let mut answers = Vec::new();
    let requests = [
        Request::AiProvidersAdd(AiProvidersAddParams {
            provider_id: "local-ollama".to_owned(),
            kind: AiProviderKindDto::OpenAiCompatible,
            display_name: "Ollama".to_owned(),
            base_url: "http://127.0.0.1:11434".to_owned(),
            default_model: "llama3".to_owned(),
            locality: AiProviderLocalityDto::Local,
            allow_file_content: Some(false),
            enabled: Some(true),
        }),
        Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: "local-ollama".to_owned(),
            secret: SECRET.to_owned(),
        }),
        Request::AiProvidersList(AiProvidersListParams {}),
        Request::AiProvidersUpdate(AiProvidersUpdateParams {
            provider_id: "local-ollama".to_owned(),
            kind: None,
            display_name: Some("Local model".to_owned()),
            base_url: None,
            default_model: None,
            locality: None,
            allow_file_content: None,
            enabled: None,
        }),
        Request::AiProvidersRemove(AiProvidersRemoveParams {
            provider_id: "local-ollama".to_owned(),
        }),
    ];
    for request in requests {
        let response = client.call(request).await.unwrap();
        answers.push(serde_json::to_string(&response).unwrap());
    }
    assert_eq!(store.get("local-ollama").unwrap(), None);

    drop(client);
    server.shutdown().await;
    core.shutdown().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(guard);

    let logs = read_logs(&data_dir);
    assert!(logs.contains("ai.providers.set_secret"), "{logs}");
    assert!(logs.contains("[redacted]"), "{logs}");
    assert!(!logs.contains(SECRET), "log file leaked the secret: {logs}");
    for answer in &answers {
        assert!(
            !answer.contains(SECRET),
            "answer leaked the secret: {answer}"
        );
    }
    temp.close().unwrap();
}
