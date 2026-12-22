//! Adapter tests against an in-process mock server on 127.0.0.1 (S7-02).
//!
//! No test contacts a foreign host, and no test touches the real Credential Manager.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nexus_ai::{
    ChatChunk, ChatMessage, ChatRequest, MAX_MODELS_RESPONSE_BYTES, MAX_SSE_LINE_BYTES,
    MAX_SSE_STREAM_BYTES, MemorySecretStore, OpenAiCompatibleProvider, Provider, SecretStore,
};
use nexus_protocol::ErrorCode;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::timeout;

const SECRET: &str = "sk-test-NEXUS-DO-NOT-LOG";

#[derive(Debug, Clone)]
struct MockRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl MockRequest {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

type Handler =
    Arc<dyn Fn(MockRequest, TcpStream) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

struct MockServer {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<MockRequest>>>,
}

impl MockServer {
    fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn requests(&self) -> Vec<MockRequest> {
        self.requests.lock().unwrap().clone()
    }
}

fn spawn_mock<F, Fut>(handler: F) -> MockServer
where
    F: Fn(MockRequest, TcpStream) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let handler: Handler = Arc::new(move |request, stream| Box::pin(handler(request, stream)));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let requests_task = Arc::clone(&requests);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            ready_tx.send(listener.local_addr().unwrap()).unwrap();
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let handler = Arc::clone(&handler);
                let requests = Arc::clone(&requests_task);
                tokio::spawn(async move {
                    if let Some(request) = read_request(&mut stream).await {
                        requests.lock().unwrap().push(request.clone());
                        handler(request, stream).await;
                    }
                });
            }
        });
    });
    let addr = ready_rx.recv().unwrap();
    MockServer { addr, requests }
}

async fn read_request(stream: &mut TcpStream) -> Option<MockRequest> {
    let mut buffer = Vec::new();
    let mut temp = [0_u8; 1024];
    let header_end = loop {
        let read = stream.read(&mut temp).await.ok()?;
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
        let read = stream.read(&mut temp).await.ok()?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&temp[..read]);
    }
    body.truncate(content_length);
    Some(MockRequest {
        method,
        path,
        headers,
        body,
    })
}

async fn respond_json(stream: &mut TcpStream, status: u16, reason: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
}

async fn respond_sse_head(stream: &mut TcpStream) {
    let _ = stream
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )
        .await;
}

fn store_with_secret() -> Arc<dyn SecretStore> {
    let store = MemorySecretStore::new();
    store.set("local-ollama", SECRET).unwrap();
    Arc::new(store)
}

fn chat_request() -> ChatRequest {
    ChatRequest {
        model: "llama3".to_owned(),
        messages: vec![ChatMessage {
            role: "user".to_owned(),
            content: "Hello".to_owned(),
        }],
    }
}

async fn collect_chunks(mut receiver: mpsc::Receiver<ChatChunk>) -> Vec<ChatChunk> {
    let mut chunks = Vec::new();
    while let Some(chunk) = timeout(Duration::from_secs(5), receiver.recv())
        .await
        .expect("chunk within timeout")
    {
        chunks.push(chunk);
    }
    chunks
}

#[tokio::test]
async fn streams_deltas_and_sends_the_secret_as_bearer_header() {
    let server = spawn_mock(|request, mut stream| async move {
        respond_sse_head(&mut stream).await;
        stream
            .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n")
            .await
            .unwrap();
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(15)).await;
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(15)).await;
        stream
            .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"lo \"}}]}\n\n")
            .await
            .unwrap();
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(15)).await;
        // Split one event in the middle of a multibyte character across two TCP writes, so the
        // adapter has to assemble it across chunk boundaries.
        stream
            .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"gr\xc3\xbc")
            .await
            .unwrap();
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(15)).await;
        stream.write_all(b"\xc3\x9fe\"}}]}\n\n").await.unwrap();
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(15)).await;
        stream
            .write_all(b"data: {\"choices\":[],\"usage\":{\"total_tokens\":5}}\n\n")
            .await
            .unwrap();
        stream.write_all(b"data: [DONE]\n\n").await.unwrap();
        stream.flush().await.unwrap();
        let _ = request;
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let receiver = provider.chat(chat_request()).await.unwrap();
    let chunks = collect_chunks(receiver).await;
    assert_eq!(
        chunks,
        vec![
            ChatChunk::Delta {
                delta: "Hel".to_owned()
            },
            ChatChunk::Delta {
                delta: "lo ".to_owned()
            },
            ChatChunk::Delta {
                delta: "grüße".to_owned()
            },
            ChatChunk::Done {
                usage: Some(json!({ "total_tokens": 5 }))
            },
        ]
    );

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/chat/completions");
    assert_eq!(
        request.headers.get("authorization").map(String::as_str),
        Some(format!("Bearer {SECRET}").as_str())
    );
    let body = request.json();
    assert_eq!(body["model"], "llama3");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(body["messages"][0]["content"], "Hello");
}

#[tokio::test]
async fn base_urls_with_or_without_v1_reach_models_and_chat() {
    let server = spawn_mock(|request, mut stream| async move {
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/v1/models") => {
                respond_json(
                    &mut stream,
                    200,
                    "OK",
                    r#"{"object":"list","data":[{"id":"llama3"}]}"#,
                )
                .await;
            }
            ("POST", "/v1/chat/completions") => {
                respond_sse_head(&mut stream).await;
                stream
                    .write_all(
                        b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n",
                    )
                    .await
                    .unwrap();
                stream.flush().await.unwrap();
            }
            other => panic!("unexpected request: {other:?}"),
        }
    });
    for base_url in [
        server.url(),
        format!("{}/v1", server.url()),
        format!("{}/v1/", server.url()),
    ] {
        let provider =
            OpenAiCompatibleProvider::new("local-ollama", base_url, store_with_secret()).unwrap();
        let models = provider.list_models().await.unwrap();
        assert_eq!(models, vec!["llama3".to_owned()]);
        let receiver = provider.chat(chat_request()).await.unwrap();
        let chunks = collect_chunks(receiver).await;
        assert_eq!(
            chunks,
            vec![
                ChatChunk::Delta {
                    delta: "ok".to_owned()
                },
                ChatChunk::Done { usage: None },
            ]
        );
    }
    let requests = server.requests();
    assert_eq!(requests.len(), 6);
    for pair in requests.chunks(2) {
        assert_eq!(pair[0].method, "GET");
        assert_eq!(pair[0].path, "/v1/models");
        assert_eq!(pair[1].method, "POST");
        assert_eq!(pair[1].path, "/v1/chat/completions");
    }
}

#[tokio::test]
async fn lists_models_and_reports_health() {
    let server = spawn_mock(|request, mut stream| async move {
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/v1/models");
        respond_json(
            &mut stream,
            200,
            "OK",
            r#"{"object":"list","data":[{"id":"llama3"},{"id":"qwen2.5"}]}"#,
        )
        .await;
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    assert_eq!(
        provider.list_models().await.unwrap(),
        vec!["llama3".to_owned(), "qwen2.5".to_owned()]
    );
    let health = provider.health().await.unwrap();
    assert!(health.ok);
    assert_eq!(
        health.models,
        vec!["llama3".to_owned(), "qwen2.5".to_owned()]
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].headers.get("authorization").map(String::as_str),
        Some(format!("Bearer {SECRET}").as_str())
    );
}

#[tokio::test]
async fn done_without_a_trailing_newline_still_sends_done() {
    let server = spawn_mock(|_request, mut stream| async move {
        respond_sse_head(&mut stream).await;
        stream
            .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: [DONE]")
            .await
            .unwrap();
        stream.flush().await.unwrap();
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let receiver = provider.chat(chat_request()).await.unwrap();
    let chunks = collect_chunks(receiver).await;
    assert_eq!(
        chunks,
        vec![
            ChatChunk::Delta {
                delta: "x".to_owned()
            },
            ChatChunk::Done { usage: None },
        ]
    );
}

#[tokio::test]
async fn no_secret_means_no_authorization_header() {
    let server = spawn_mock(|_request, mut stream| async move {
        respond_json(&mut stream, 200, "OK", r#"{"data":[]}"#).await;
    });
    let store: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    let provider = OpenAiCompatibleProvider::new("local-ollama", server.url(), store).unwrap();
    assert!(provider.list_models().await.unwrap().is_empty());
    let requests = server.requests();
    assert!(!requests[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn maps_401_and_403_to_provider_auth_without_echoing_the_key() {
    let server = spawn_mock(|request, mut stream| async move {
        let body = format!("echo: {SECRET}");
        if request.path == "/v1/models" {
            respond_json(&mut stream, 401, "Unauthorized", &body).await;
        } else {
            respond_json(&mut stream, 403, "Forbidden", &body).await;
        }
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let error = provider.list_models().await.unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "provider_auth");
    assert!(!yaml_like(&error).contains(SECRET));

    let error = provider.chat(chat_request()).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(error.details.as_ref().unwrap()["reason"], "provider_auth");
    assert!(!yaml_like(&error).contains(SECRET));
}

fn yaml_like(error: &nexus_protocol::NexusError) -> String {
    serde_json::to_string(error).unwrap()
}

#[tokio::test]
async fn maps_500_to_provider_error_with_status_and_no_response_text() {
    let server = spawn_mock(|_request, mut stream| async move {
        let body = format!("provider failure with {SECRET}");
        respond_json(&mut stream, 500, "Internal Server Error", &body).await;
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let error = provider.list_models().await.unwrap_err();
    assert_eq!(error.code, ErrorCode::ProviderError);
    assert_eq!(error.details.as_ref().unwrap()["status"], 500);
    assert!(!yaml_like(&error).contains(SECRET));
    assert!(!error.message.contains("provider failure"));
}

#[tokio::test]
async fn timeout_is_a_provider_error_with_reason_timeout() {
    let server = spawn_mock(|_request, mut stream| async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        respond_json(&mut stream, 200, "OK", r#"{"data":[]}"#).await;
    });
    let provider = OpenAiCompatibleProvider::with_timeouts(
        "local-ollama",
        server.url(),
        store_with_secret(),
        Duration::from_millis(200),
        Duration::from_millis(150),
    )
    .unwrap();
    let started = Instant::now();
    let error = provider.health().await.unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(900));
    assert_eq!(error.code, ErrorCode::ProviderError);
    assert_eq!(error.details.unwrap()["reason"], "timeout");
}

#[tokio::test]
async fn timeout_during_stream_sends_an_error_chunk() {
    let server = spawn_mock(|_request, mut stream| async move {
        respond_sse_head(&mut stream).await;
        stream
            .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n")
            .await
            .unwrap();
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
    });
    let provider = OpenAiCompatibleProvider::with_timeouts(
        "local-ollama",
        server.url(),
        store_with_secret(),
        Duration::from_millis(200),
        Duration::from_millis(180),
    )
    .unwrap();
    let receiver = provider.chat(chat_request()).await.unwrap();
    let chunks = collect_chunks(receiver).await;
    assert_eq!(
        chunks.first(),
        Some(&ChatChunk::Delta {
            delta: "first".to_owned()
        })
    );
    match chunks.last() {
        Some(ChatChunk::Error { error }) => {
            assert_eq!(error.code, ErrorCode::ProviderError);
            assert_eq!(
                error.details.as_ref().unwrap()["reason"],
                Value::String("timeout".to_owned())
            );
        }
        other => panic!("expected timeout error chunk, got {other:?}"),
    }
}

#[tokio::test]
async fn dropping_the_receiver_cancels_the_stream() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_handler = Arc::clone(&cancelled);
    let server = spawn_mock(move |_request, mut stream| {
        let cancelled = Arc::clone(&cancelled_handler);
        async move {
            respond_sse_head(&mut stream).await;
            stream
                .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n")
                .await
                .unwrap();
            stream.flush().await.unwrap();
            for index in 0..50 {
                tokio::time::sleep(Duration::from_millis(20)).await;
                let line = format!(
                    "data: {{\"choices\":[{{\"delta\":{{\"content\":\"part-{index}\"}}}}]}}\n\n"
                );
                if stream.write_all(line.as_bytes()).await.is_err() {
                    cancelled.store(true, Ordering::SeqCst);
                    return;
                }
                if stream.flush().await.is_err() {
                    cancelled.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let mut receiver = provider.chat(chat_request()).await.unwrap();
    let first = timeout(Duration::from_secs(2), receiver.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        first,
        ChatChunk::Delta {
            delta: "first".to_owned()
        }
    );
    // Drain a little so the stream is mid-way, then drop the receiver.
    drop(receiver);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !cancelled.load(Ordering::SeqCst) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        cancelled.load(Ordering::SeqCst),
        "dropping the receiver must close the HTTP response"
    );
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let target_hits = Arc::new(AtomicUsize::new(0));
    let target_hits_handler = Arc::clone(&target_hits);
    let target = spawn_mock(move |_request, mut stream| {
        let hits = Arc::clone(&target_hits_handler);
        async move {
            hits.fetch_add(1, Ordering::SeqCst);
            respond_json(&mut stream, 200, "OK", r#"{"data":[]}"#).await;
        }
    });
    let location = format!("{}/v1/models", target.url());
    let redirector = spawn_mock(move |_request, mut stream| {
        let location = location.clone();
        async move {
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", redirector.url(), store_with_secret())
            .unwrap();
    let error = provider.list_models().await.unwrap_err();
    assert_eq!(error.code, ErrorCode::ProviderError);
    assert_eq!(error.details.unwrap()["status"], 302);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(target_hits.load(Ordering::SeqCst), 0);
    assert_eq!(redirector.requests().len(), 1);
}

#[tokio::test]
async fn oversized_sse_line_is_reported_as_too_large() {
    let server = spawn_mock(|_request, mut stream| async move {
        respond_sse_head(&mut stream).await;
        let mut line = b"data: ".to_vec();
        line.extend(std::iter::repeat_n(b'x', MAX_SSE_LINE_BYTES + 1));
        let _ = stream.write_all(&line).await;
        let _ = stream.write_all(b"\n\n").await;
        let _ = stream.flush().await;
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let receiver = provider.chat(chat_request()).await.unwrap();
    let chunks = collect_chunks(receiver).await;
    assert_eq!(chunks.len(), 1);
    match &chunks[0] {
        ChatChunk::Error { error } => {
            assert_eq!(error.code, ErrorCode::TooLarge);
            assert_eq!(
                error.details.as_ref().unwrap()["reason"],
                "response_too_large"
            );
        }
        other => panic!("expected too_large error, got {other:?}"),
    }
}

#[tokio::test]
async fn oversized_sse_stream_total_is_reported_as_too_large() {
    let server = spawn_mock(|_request, mut stream| async move {
        respond_sse_head(&mut stream).await;
        let mut line = vec![b':'];
        line.extend(std::iter::repeat_n(b'x', 60_000));
        line.push(b'\n');
        let mut written = 0_usize;
        while written <= MAX_SSE_STREAM_BYTES {
            if stream.write_all(&line).await.is_err() {
                break;
            }
            written += line.len();
        }
        let _ = stream.flush().await;
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let receiver = provider.chat(chat_request()).await.unwrap();
    let chunks = collect_chunks(receiver).await;
    assert!(
        chunks.iter().any(|chunk| matches!(
            chunk,
            ChatChunk::Error { error }
                if error.code == ErrorCode::TooLarge
                    && error.details.as_ref().unwrap()["reason"] == "response_too_large"
        )),
        "expected too_large error, got {chunks:?}"
    );
}

#[tokio::test]
async fn oversized_models_response_is_reported_as_too_large() {
    let server = spawn_mock(|_request, mut stream| async move {
        let body = "x".repeat(MAX_MODELS_RESPONSE_BYTES + 1);
        respond_json(&mut stream, 200, "OK", &body).await;
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let error = provider.list_models().await.unwrap_err();
    assert_eq!(error.code, ErrorCode::TooLarge);
    assert_eq!(
        error.details.as_ref().unwrap()["reason"],
        "response_too_large"
    );
}

#[tokio::test]
async fn invalid_sse_json_sends_an_error_chunk() {
    let server = spawn_mock(|_request, mut stream| async move {
        respond_sse_head(&mut stream).await;
        stream
            .write_all(b"data: not-json\n\ndata: [DONE]\n\n")
            .await
            .unwrap();
        stream.flush().await.unwrap();
    });
    let provider =
        OpenAiCompatibleProvider::new("local-ollama", server.url(), store_with_secret()).unwrap();
    let receiver = provider.chat(chat_request()).await.unwrap();
    let chunks = collect_chunks(receiver).await;
    assert_eq!(chunks.len(), 1);
    match &chunks[0] {
        ChatChunk::Error { error } => {
            assert_eq!(error.code, ErrorCode::ProviderError);
            assert_eq!(
                error.details.as_ref().unwrap()["reason"],
                "invalid_response"
            );
        }
        other => panic!("expected invalid_response error, got {other:?}"),
    }
}
