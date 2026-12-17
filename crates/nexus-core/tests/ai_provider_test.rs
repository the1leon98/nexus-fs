//! `ai.providers.test` against a mock server on 127.0.0.1 (S7-02, SEC-23 part 2).

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_core::{
    ClientInfo, Core, CoreConfig, MemorySecretStore, Principal, RequestContext, SecretStore,
    SessionId,
};
use nexus_db::Db;
use nexus_protocol::{
    AiProviderKindDto, AiProviderLocalityDto, AiProvidersAddParams, AiProvidersSetSecretParams,
    AiProvidersTestParams, ErrorCode, Request, Response,
};

const SECRET: &str = "sk-test-NEXUS-DO-NOT-LOG";

fn desktop() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("ai-provider-test", "0.0.0"),
    )
}

#[derive(Debug, Clone, Default)]
struct Recorded {
    method: String,
    path: String,
    authorization: Option<String>,
}

struct MockServer {
    url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
}

fn spawn_mock(status: u16, reason: &'static str, body: String) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let requests_thread = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            if let Some(recorded) = read_request(&mut stream) {
                requests_thread.lock().unwrap().push(recorded);
            }
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    MockServer {
        url: format!("http://{addr}"),
        requests,
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Recorded> {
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
    let mut request_line = lines.next()?.split_whitespace();
    let method = request_line.next()?.to_owned();
    let path = request_line.next()?.to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    Some(Recorded {
        method,
        path,
        authorization: headers.get("authorization").cloned(),
    })
}

async fn add_provider(core: &Core, provider_id: &str, base_url: &str) {
    core.handle(
        &desktop(),
        Request::AiProvidersAdd(AiProvidersAddParams {
            provider_id: provider_id.to_owned(),
            kind: AiProviderKindDto::OpenAiCompatible,
            display_name: "Mock".to_owned(),
            base_url: base_url.to_owned(),
            default_model: "llama3".to_owned(),
            locality: AiProviderLocalityDto::Local,
            allow_file_content: Some(false),
            enabled: Some(true),
        }),
    )
    .await
    .unwrap();
    core.handle(
        &desktop(),
        Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: provider_id.to_owned(),
            secret: SECRET.to_owned(),
        }),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn provider_test_returns_models_duration_and_audits_provider_used() {
    let server = spawn_mock(
        200,
        "OK",
        r#"{"object":"list","data":[{"id":"llama3"},{"id":"qwen2.5"}]}"#.to_owned(),
    );
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let store = Arc::new(MemorySecretStore::new());
    let secrets: Arc<dyn SecretStore> = store.clone();
    let core = Core::start(CoreConfig::new("0.1.0-test", &data_dir), secrets)
        .await
        .unwrap();
    add_provider(&core, "local-mock", &server.url).await;

    let response = core
        .handle(
            &desktop(),
            Request::AiProvidersTest(AiProvidersTestParams {
                provider_id: "local-mock".to_owned(),
            }),
        )
        .await
        .unwrap();
    let serialized = serde_json::to_string(&response).unwrap();
    assert!(!serialized.contains(SECRET));
    match response {
        Response::AiProvidersTest(result) => {
            assert_eq!(result.provider_id, "local-mock");
            assert!(result.ok);
            assert_eq!(
                result.models,
                vec!["llama3".to_owned(), "qwen2.5".to_owned()]
            );
        }
        other => panic!("wrong response: {other:?}"),
    }

    let requests = server.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/v1/models");
    assert_eq!(
        requests[0].authorization.as_deref(),
        Some(format!("Bearer {SECRET}").as_str())
    );

    let db = Db::open(data_dir.join("database").join("nexus.db"))
        .await
        .unwrap();
    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT event_type, target, details_json FROM audit_events \
         WHERE event_type = 'provider_used'",
    )
    .fetch_all(&mut *db.read().await.unwrap())
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let (event_type, target, details) = &rows[0];
    assert_eq!(event_type, "provider_used");
    assert_eq!(target.as_deref(), Some("local-mock"));
    let details_text = details.as_deref().unwrap_or("");
    assert!(details_text.contains("\"ok\":true"));
    assert!(details_text.contains("\"models_count\":2"));
    assert!(!details_text.contains(SECRET));
    assert!(
        !details_text.contains("qwen2.5"),
        "audit carries no content"
    );
    db.close().await;

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn provider_test_401_echoing_the_key_leaks_nothing_and_stays_permission_denied() {
    let server = spawn_mock(
        401,
        "Unauthorized",
        format!("Unauthorized: bad key {SECRET}"),
    );
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let store = Arc::new(MemorySecretStore::new());
    let secrets: Arc<dyn SecretStore> = store.clone();
    let core = Core::start(CoreConfig::new("0.1.0-test", &data_dir), secrets)
        .await
        .unwrap();
    add_provider(&core, "local-mock", &server.url).await;

    let error = core
        .handle(
            &desktop(),
            Request::AiProvidersTest(AiProvidersTestParams {
                provider_id: "local-mock".to_owned(),
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "provider_auth");
    let serialized = serde_json::to_string(&error).unwrap();
    assert!(!serialized.contains(SECRET), "{serialized}");
    assert!(!error.message.contains(SECRET));

    let db = Db::open(data_dir.join("database").join("nexus.db"))
        .await
        .unwrap();
    let rows: Vec<(Option<String>,)> =
        sqlx::query_as("SELECT details_json FROM audit_events WHERE event_type = 'provider_used'")
            .fetch_all(&mut *db.read().await.unwrap())
            .await
            .unwrap();
    assert_eq!(rows.len(), 1);
    let details = rows[0].0.as_deref().unwrap_or("");
    assert!(details.contains("\"ok\":false"));
    assert!(details.contains("PERMISSION_DENIED"));
    assert!(!details.contains(SECRET));
    db.close().await;

    core.shutdown().await;
    temp.close().unwrap();
}
