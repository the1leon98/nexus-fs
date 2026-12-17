//! OpenAI-compatible provider adapter (API.md 7, D-147, S7-02).
//!
//! `POST {base_url}/v1/chat/completions` with `stream: true` and `GET {base_url}/v1/models`.
//! The API key is read from the [`SecretStore`] on every call and never cached. Redirects are
//! disabled and error responses never include the provider's response text (it could echo the
//! key).

use std::sync::Arc;
use std::time::Duration;

use nexus_protocol::{ErrorCode, NexusError};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::provider::{
    ChatChunk, ChatMessage, ChatRequest, Provider, ProviderFuture, ProviderHealth, ProviderInfo,
};
use crate::secrets::SecretStore;
use crate::sse::{SseEvent, SseParser};

/// Timeout for establishing a connection, in seconds (API.md 7).
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Total timeout for one request including streaming, in seconds (API.md 7).
pub const DEFAULT_TOTAL_TIMEOUT: Duration = Duration::from_secs(300);
/// Capacity of the chunk channel between the stream task and the caller.
const CHUNK_BUFFER: usize = 16;

/// OpenAI-compatible provider (Ollama, LM Studio, llama.cpp and cloud APIs).
#[derive(Debug, Clone)]
pub struct OpenAiCompatibleProvider {
    provider_id: String,
    base_url: String,
    secrets: Arc<dyn SecretStore>,
    client: Client,
    total_timeout: Duration,
}

impl OpenAiCompatibleProvider {
    /// Creates an adapter with the default timeouts (connect 10 s, total 300 s).
    ///
    /// # Errors
    /// Returns `INTERNAL` when the HTTP client cannot be built.
    pub fn new(
        provider_id: impl Into<String>,
        base_url: impl Into<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, NexusError> {
        Self::with_timeouts(
            provider_id,
            base_url,
            secrets,
            DEFAULT_CONNECT_TIMEOUT,
            DEFAULT_TOTAL_TIMEOUT,
        )
    }

    /// Creates an adapter with custom timeouts (used by tests for timeout cases).
    ///
    /// # Errors
    /// Returns `INTERNAL` when the HTTP client cannot be built.
    pub fn with_timeouts(
        provider_id: impl Into<String>,
        base_url: impl Into<String>,
        secrets: Arc<dyn SecretStore>,
        connect_timeout: Duration,
        total_timeout: Duration,
    ) -> Result<Self, NexusError> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(connect_timeout)
            .build()
            .map_err(|_| client_error())?;
        Ok(Self {
            provider_id: provider_id.into(),
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            secrets,
            client,
            total_timeout,
        })
    }

    /// Provider identifier whose key is read from the secret store.
    #[must_use]
    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn models_url(&self) -> String {
        format!("{}/v1/models", self.base_url)
    }

    fn chat_url(&self) -> String {
        format!("{}/v1/chat/completions", self.base_url)
    }

    fn authorization(&self) -> Result<Option<String>, NexusError> {
        match self.secrets.get(&self.provider_id) {
            Ok(Some(secret)) => Ok(Some(format!("Bearer {secret}"))),
            Ok(None) => Ok(None),
            Err(_) => Err(credential_error()),
        }
    }
}

impl Provider for OpenAiCompatibleProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            provider_id: self.provider_id.clone(),
            base_url: self.base_url.clone(),
            kind: "openai_compatible".to_owned(),
        }
    }

    fn list_models(&self) -> ProviderFuture<'_, Vec<String>> {
        let client = self.client.clone();
        let url = self.models_url();
        let deadline = Instant::now() + self.total_timeout;
        let auth = self.authorization();
        Box::pin(async move {
            let auth = auth?;
            let mut request = client.get(url).header(ACCEPT, "application/json");
            if let Some(auth) = auth {
                request = request.header(AUTHORIZATION, auth);
            }
            let response = send_with_deadline(request, deadline).await?;
            if !response.status().is_success() {
                return Err(status_error(response.status()));
            }
            let parsed: ModelsResponse = tokio::time::timeout_at(deadline, response.json())
                .await
                .map_err(|_| timeout_error())?
                .map_err(|_| invalid_response_error())?;
            Ok(parsed.data.into_iter().map(|entry| entry.id).collect())
        })
    }

    fn chat(&self, request: ChatRequest) -> ProviderFuture<'_, mpsc::Receiver<ChatChunk>> {
        let client = self.client.clone();
        let url = self.chat_url();
        let deadline = Instant::now() + self.total_timeout;
        let auth = self.authorization();
        Box::pin(async move {
            let auth = auth?;
            let body = WireChatRequest {
                model: &request.model,
                messages: &request.messages,
                stream: true,
            };
            let mut builder = client
                .post(url)
                .header(CONTENT_TYPE, "application/json")
                .header(ACCEPT, "text/event-stream")
                .json(&body);
            if let Some(auth) = auth {
                builder = builder.header(AUTHORIZATION, auth);
            }
            let response = send_with_deadline(builder, deadline).await?;
            if !response.status().is_success() {
                return Err(status_error(response.status()));
            }
            let (sender, receiver) = mpsc::channel(CHUNK_BUFFER);
            tokio::spawn(stream_response(response, sender, deadline));
            Ok(receiver)
        })
    }

    fn health(&self) -> ProviderFuture<'_, ProviderHealth> {
        Box::pin(async move {
            let models = self.list_models().await?;
            Ok(ProviderHealth { ok: true, models })
        })
    }
}

#[derive(serde::Serialize)]
struct WireChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    stream: bool,
}

#[derive(Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
}

#[derive(Deserialize)]
struct WireChunk {
    #[serde(default)]
    choices: Vec<WireChoice>,
    #[serde(default)]
    usage: Option<Value>,
}

#[derive(Deserialize)]
struct WireChoice {
    #[serde(default)]
    delta: Option<WireDelta>,
}

#[derive(Deserialize)]
struct WireDelta {
    #[serde(default)]
    content: Option<String>,
}

enum StreamOutcome {
    Continue,
    Done,
    Cancelled,
}

async fn send_with_deadline(
    request: reqwest::RequestBuilder,
    deadline: Instant,
) -> Result<reqwest::Response, NexusError> {
    match tokio::time::timeout_at(deadline, request.send()).await {
        Ok(Ok(response)) => Ok(response),
        Ok(Err(error)) => Err(map_reqwest_error(&error)),
        Err(_) => Err(timeout_error()),
    }
}

async fn stream_response(
    mut response: reqwest::Response,
    sender: mpsc::Sender<ChatChunk>,
    deadline: Instant,
) {
    let mut parser = SseParser::new();
    let mut usage: Option<Value> = None;
    loop {
        let chunk = tokio::select! {
            () = sender.closed() => return,
            result = tokio::time::timeout_at(deadline, response.chunk()) => {
                match result {
                    Err(_) => {
                        let _ = sender.send(ChatChunk::Error { error: timeout_error() }).await;
                        return;
                    }
                    Ok(Ok(Some(chunk))) => chunk,
                    Ok(Ok(None)) => {
                        let outcome = match parser.finish() {
                            Ok(events) => process_events(events, &mut usage, &sender).await,
                            Err(_) => {
                                let _ = sender
                                    .send(ChatChunk::Error {
                                        error: invalid_response_error(),
                                    })
                                    .await;
                                return;
                            }
                        };
                        if matches!(outcome, StreamOutcome::Cancelled) {
                            return;
                        }
                        let _ = sender.send(ChatChunk::Done { usage }).await;
                        return;
                    }
                    Ok(Err(error)) => {
                        let _ = sender
                            .send(ChatChunk::Error {
                                error: map_reqwest_error(&error),
                            })
                            .await;
                        return;
                    }
                }
            }
        };
        let events = match parser.push(&chunk) {
            Ok(events) => events,
            Err(_) => {
                let _ = sender
                    .send(ChatChunk::Error {
                        error: invalid_response_error(),
                    })
                    .await;
                return;
            }
        };
        match process_events(events, &mut usage, &sender).await {
            StreamOutcome::Continue => {}
            StreamOutcome::Done => {
                let _ = sender.send(ChatChunk::Done { usage }).await;
                return;
            }
            StreamOutcome::Cancelled => return,
        }
    }
}

async fn process_events(
    events: Vec<SseEvent>,
    usage: &mut Option<Value>,
    sender: &mpsc::Sender<ChatChunk>,
) -> StreamOutcome {
    for event in events {
        match event {
            SseEvent::Done => return StreamOutcome::Done,
            SseEvent::Data(payload) => {
                let Ok(chunk) = serde_json::from_str::<WireChunk>(&payload) else {
                    let _ = sender
                        .send(ChatChunk::Error {
                            error: invalid_response_error(),
                        })
                        .await;
                    return StreamOutcome::Cancelled;
                };
                if chunk.usage.is_some() {
                    *usage = chunk.usage;
                }
                for choice in chunk.choices {
                    if let Some(delta) = choice.delta.and_then(|delta| delta.content)
                        && !delta.is_empty()
                        && sender.send(ChatChunk::Delta { delta }).await.is_err()
                    {
                        return StreamOutcome::Cancelled;
                    }
                }
            }
        }
    }
    StreamOutcome::Continue
}

fn map_reqwest_error(error: &reqwest::Error) -> NexusError {
    if error.is_timeout() {
        timeout_error()
    } else if error.is_connect() {
        network_error()
    } else {
        NexusError::new(ErrorCode::ProviderError, "The AI provider request failed")
    }
}

fn status_error(status: StatusCode) -> NexusError {
    if matches!(status.as_u16(), 401 | 403) {
        NexusError::new(
            ErrorCode::PermissionDenied,
            "The AI provider rejected the credentials",
        )
        .with_details(json!({ "reason": "provider_auth" }))
    } else {
        NexusError::new(
            ErrorCode::ProviderError,
            "The AI provider returned an error",
        )
        .with_details(json!({ "status": status.as_u16() }))
    }
}

fn timeout_error() -> NexusError {
    NexusError::new(
        ErrorCode::ProviderError,
        "The AI provider did not answer in time",
    )
    .with_details(json!({ "reason": "timeout" }))
}

fn invalid_response_error() -> NexusError {
    NexusError::new(
        ErrorCode::ProviderError,
        "The AI provider returned an invalid response",
    )
    .with_details(json!({ "reason": "invalid_response" }))
}

fn network_error() -> NexusError {
    NexusError::new(
        ErrorCode::ProviderError,
        "The AI provider could not be reached",
    )
    .with_details(json!({ "reason": "network" }))
}

fn credential_error() -> NexusError {
    NexusError::new(
        ErrorCode::Internal,
        "The credential store reported an error",
    )
}

fn client_error() -> NexusError {
    NexusError::new(
        ErrorCode::Internal,
        "The AI provider client could not be created",
    )
}
