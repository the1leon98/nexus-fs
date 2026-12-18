//! Windows named-pipe server for the NEXUS protocol (ARCHITECTURE.md 4, SECURITY.md 12).
//!
//! The server owns the pipe name and accepts connections over the Windows named-pipe transport.
//! It knows neither the core nor its database: the host passes a [`Handler`], a
//! [`PrincipalResolver`] that maps a `session.hello` to a principal, and an [`EventSource`] for
//! server notifications.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use nexus_protocol::{
    ClientInfo, ErrorCode, Event, JsonRpcVersion, NexusError, Principal, Request, RequestContext,
    RpcError, RpcErrorResponse, RpcId, RpcRequest, RpcResponse, SessionHelloParams,
    SessionHelloResult, SessionId,
};
use serde_json::{Value, json};
use tokio::io::AsyncWrite;
use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::framing::{self, MAX_MESSAGE_SIZE};
use crate::security::{self, PipeSecurity};
use crate::{Handler, PipeError};

/// Default time limit for the first message (`session.hello`, SECURITY.md 12).
pub const DEFAULT_HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Default capacity of the bounded event buffer per connection.
pub const DEFAULT_EVENT_BUFFER: usize = 64;
/// Capacity of the response queue shared with the connection writer task.
const RESPONSE_BUFFER: usize = 64;

/// Inline resolver future, mirroring [`crate::ResponseFuture`] without a new dependency.
pub type ResolverFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Principal, NexusError>> + Send + 'a>>;

/// Determines the caller principal from a `session.hello` message.
///
/// The host implements this trait (for example by looking up an agent profile in `nexus-core`);
/// `nexus-ipc` itself does not know the database or the core. The principal is always derived on
/// the server from the hello fields; no request field can override it (SECURITY.md 2, SEC-20).
pub trait PrincipalResolver: Send + Sync {
    /// Resolves the principal for a validated hello message, or rejects the session.
    fn resolve<'a>(&'a self, hello: &'a SessionHelloParams) -> ResolverFuture<'a>;
}

/// Source of server events for subscribed connections.
///
/// The host usually forwards [`nexus_core::Core::subscribe`] through a small adapter.
pub trait EventSource: Send + Sync {
    /// Returns a subscription that receives events from now on.
    fn subscribe(&self) -> broadcast::Receiver<Event>;
}

impl EventSource for broadcast::Sender<Event> {
    fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.subscribe()
    }
}

/// Configuration of a [`PipeServer`].
#[derive(Debug, Clone)]
pub struct PipeServerConfig {
    /// Data folder used for the pipe-name hash. `None` produces the user-only pipe name.
    pub data_dir: Option<PathBuf>,
    /// Server version reported in `session.hello`.
    pub server_version: String,
    /// Time limit for the first `session.hello` message; defaults to five seconds.
    pub hello_timeout: Duration,
    /// Number of events buffered per connection before newer events are dropped.
    pub event_buffer: usize,
}

impl Default for PipeServerConfig {
    fn default() -> Self {
        Self {
            data_dir: security::env_data_dir(),
            server_version: env!("CARGO_PKG_VERSION").to_owned(),
            hello_timeout: DEFAULT_HELLO_TIMEOUT,
            event_buffer: DEFAULT_EVENT_BUFFER,
        }
    }
}

/// A bound named-pipe server accepting connections in the background.
pub struct PipeServer {
    pipe_name: String,
    shutdown: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
    dropped_events: Arc<AtomicU64>,
    connections: Arc<AtomicUsize>,
}

/// Keeps the connection counter of a [`PipeServer`] correct for the lifetime of a connection.
struct ConnectionGuard {
    connections: Arc<AtomicUsize>,
}

impl ConnectionGuard {
    fn new(connections: &Arc<AtomicUsize>) -> Self {
        connections.fetch_add(1, Ordering::SeqCst);
        Self {
            connections: Arc::clone(connections),
        }
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

impl std::fmt::Debug for PipeServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PipeServer")
            .field("pipe_name", &self.pipe_name)
            .field(
                "dropped_events",
                &self.dropped_events.load(Ordering::Relaxed),
            )
            .finish()
    }
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
    }
}

impl PipeServer {
    /// Binds the pipe with the default SID and `NEXUS_DATA_DIR` name and starts accepting.
    ///
    /// # Errors
    /// Returns an error when the name cannot be derived, the security descriptor cannot be built
    /// or the pipe already exists (SEC-21).
    pub async fn bind(
        config: PipeServerConfig,
        handler: Arc<dyn Handler>,
        resolver: Arc<dyn PrincipalResolver>,
        events: Arc<dyn EventSource>,
    ) -> Result<Self, PipeError> {
        let pipe_name = security::pipe_name_for_data_dir(config.data_dir.as_deref())?;
        let mut security = PipeSecurity::for_current_user()?;
        let first_instance = create_instance(&pipe_name, &mut security, true)?;

        let config = Arc::new(config);
        let (shutdown, shutdown_rx) = watch::channel(false);
        let dropped_events = Arc::new(AtomicU64::new(0));
        let connections = Arc::new(AtomicUsize::new(0));
        let task_dropped = Arc::clone(&dropped_events);
        let task_connections = Arc::clone(&connections);
        let task_pipe_name = pipe_name.clone();
        let task = tokio::spawn(async move {
            accept_loop(
                first_instance,
                task_pipe_name,
                config,
                security,
                handler,
                resolver,
                events,
                shutdown_rx,
                task_dropped,
                task_connections,
            )
            .await;
        });

        Ok(Self {
            pipe_name,
            shutdown,
            task: Some(task),
            dropped_events,
            connections,
        })
    }

    /// Returns the full pipe name this server bound.
    #[must_use]
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    /// Returns how many events were dropped because a client was too slow to read them.
    #[must_use]
    pub fn dropped_events(&self) -> u64 {
        self.dropped_events.load(Ordering::Relaxed)
    }

    /// Returns how many client connections are currently accepted and not yet closed.
    #[must_use]
    pub fn active_connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    /// Stops accepting new connections and closes the listening instance.
    pub async fn shutdown(mut self) {
        let _ = self.shutdown.send(true);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

fn create_instance(
    pipe_name: &str,
    security: &mut PipeSecurity,
    first_instance: bool,
) -> Result<NamedPipeServer, PipeError> {
    let mut options = ServerOptions::new();
    options
        .pipe_mode(PipeMode::Byte)
        .first_pipe_instance(first_instance)
        .reject_remote_clients(true);
    // SAFETY: the pointer comes from `PipeSecurity`, which keeps the descriptor buffer alive for
    // the whole call. The descriptor has a protected single-entry DACL for the current user.
    let server = unsafe {
        options.create_with_security_attributes_raw(pipe_name, security.attributes_mut_ptr())
    }?;
    Ok(server)
}

#[allow(clippy::too_many_arguments)]
async fn accept_loop(
    mut instance: NamedPipeServer,
    pipe_name: String,
    config: Arc<PipeServerConfig>,
    mut security: PipeSecurity,
    handler: Arc<dyn Handler>,
    resolver: Arc<dyn PrincipalResolver>,
    events: Arc<dyn EventSource>,
    mut shutdown: watch::Receiver<bool>,
    dropped_events: Arc<AtomicU64>,
    connections: Arc<AtomicUsize>,
) {
    loop {
        if *shutdown.borrow() {
            break;
        }
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
            connected = instance.connect() => {
                if let Err(error) = connected {
                    tracing::warn!(%error, "named-pipe connect failed");
                    break;
                }
            }
        }

        let next = match create_instance(&pipe_name, &mut security, false) {
            Ok(next) => next,
            Err(error) => {
                tracing::warn!(%error, "could not create the next named-pipe instance");
                break;
            }
        };
        let connected_instance = std::mem::replace(&mut instance, next);

        let connection_handler = Arc::clone(&handler);
        let connection_resolver = Arc::clone(&resolver);
        let connection_events = Arc::clone(&events);
        let connection_config = Arc::clone(&config);
        let connection_dropped = Arc::clone(&dropped_events);
        let connection_guard = ConnectionGuard::new(&connections);
        tokio::spawn(async move {
            let _connection_guard = connection_guard;
            handle_connection(
                connected_instance,
                connection_handler,
                connection_resolver,
                connection_events,
                connection_config,
                connection_dropped,
            )
            .await;
        });
    }
}

async fn handle_connection(
    mut pipe: NamedPipeServer,
    handler: Arc<dyn Handler>,
    resolver: Arc<dyn PrincipalResolver>,
    events: Arc<dyn EventSource>,
    config: Arc<PipeServerConfig>,
    dropped_events: Arc<AtomicU64>,
) {
    let mut hello_id;
    let session_id = SessionId::new();

    // The first message must be session.hello within the configured time limit.
    let first_message = match timeout(config.hello_timeout, framing::read_frame(&mut pipe)).await {
        Ok(Ok(Some(payload))) => payload,
        Ok(Ok(None)) => return,
        Ok(Err(error)) => {
            tracing::debug!(%error, "closing pipe connection during handshake");
            return;
        }
        Err(_) => {
            tracing::debug!("closing pipe connection: session.hello timed out");
            return;
        }
    };

    let value: Value = match serde_json::from_slice(&first_message) {
        Ok(value) => value,
        Err(_) => {
            let _ = send_handshake_error(
                &mut pipe,
                None,
                NexusError::new(ErrorCode::InvalidArgument, "The message is not valid JSON"),
            )
            .await;
            return;
        }
    };
    hello_id = request_id(&value).or_else(|| {
        value
            .get("id")
            .and_then(|id| serde_json::from_value::<RpcId>(id.clone()).ok())
    });
    if value.get("method").and_then(Value::as_str) != Some("session.hello") {
        let _ = send_handshake_error(
            &mut pipe,
            hello_id,
            NexusError::new(
                ErrorCode::InvalidArgument,
                "The first message must be session.hello",
            ),
        )
        .await;
        return;
    }

    let rpc_request: RpcRequest = match serde_json::from_value(value) {
        Ok(request) => request,
        Err(error) => {
            let _ = send_handshake_error(
                &mut pipe,
                hello_id,
                NexusError::new(
                    ErrorCode::InvalidArgument,
                    format!("The request does not match the NEXUS protocol: {error}"),
                ),
            )
            .await;
            return;
        }
    };
    hello_id = Some(rpc_request.id.clone());
    let Request::SessionHello(params) = rpc_request.request else {
        let _ = send_handshake_error(
            &mut pipe,
            hello_id,
            NexusError::new(
                ErrorCode::InvalidArgument,
                "The first message must be session.hello",
            ),
        )
        .await;
        return;
    };
    if let Err(error) = validate_protocol_version(&params.protocol_version) {
        let _ = send_handshake_error(&mut pipe, hello_id, error).await;
        return;
    }
    let hello_params = params;

    let principal = match resolver.resolve(&hello_params).await {
        Ok(principal) => principal,
        Err(error) => {
            let _ = send_handshake_error(&mut pipe, hello_id, error).await;
            return;
        }
    };

    let mut capabilities: Vec<String> = Request::ALL_METHOD_NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    capabilities.push("events.subscribe".to_owned());
    let hello_result = SessionHelloResult {
        session_id,
        server_version: config.server_version.clone(),
        protocol_version: nexus_protocol::protocol_version_string(),
        principal: principal.as_wire_name(),
        capabilities,
    };
    let hello_response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: hello_id,
        result: hello_result,
    };
    let hello_payload = match serde_json::to_vec(&hello_response) {
        Ok(payload) => payload,
        Err(_) => return,
    };
    if framing::write_frame(&mut pipe, &hello_payload)
        .await
        .is_err()
    {
        return;
    }

    let context = RequestContext::new(
        principal,
        session_id,
        ClientInfo::new(
            hello_params.client.name.clone(),
            hello_params.client.version.clone(),
        )
        .with_display(hello_params.client.display.clone()),
    );

    let (mut reader, writer) = tokio::io::split(pipe);
    let (response_tx, response_rx) = mpsc::channel::<Vec<u8>>(RESPONSE_BUFFER);
    let (event_tx, event_rx) = mpsc::channel::<Vec<u8>>(config.event_buffer.max(1));
    let (close_tx, close_rx) = watch::channel(false);

    let writer_close_tx = close_tx.clone();
    let writer_task = tokio::spawn(async move {
        if write_loop(writer, response_rx, event_rx, close_rx)
            .await
            .is_err()
        {
            let _ = writer_close_tx.send(true);
        }
    });

    let mut event_pumps: Vec<JoinHandle<()>> = Vec::new();
    let mut subscribed = false;
    let mut close_watch = close_tx.subscribe();

    loop {
        let frame = tokio::select! {
            changed = close_watch.changed() => {
                if changed.is_err() || *close_watch.borrow() {
                    break;
                }
                continue;
            }
            frame = framing::read_frame(&mut reader) => {
                match frame {
                    Ok(Some(frame)) => frame,
                    Ok(None) | Err(_) => break,
                }
            }
        };

        let value: Value = match serde_json::from_slice(&frame) {
            Ok(value) => value,
            Err(_) => {
                let response = error_frame(
                    None,
                    NexusError::new(ErrorCode::InvalidArgument, "The message is not valid JSON"),
                );
                let _ = send_async(&response_tx, response).await;
                continue;
            }
        };
        let id = request_id(&value);
        if value.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            let response = error_frame(
                id,
                NexusError::new(
                    ErrorCode::InvalidArgument,
                    "jsonrpc must be 2.0 in every request",
                ),
            );
            let _ = send_async(&response_tx, response).await;
            continue;
        }

        if value.get("method").and_then(Value::as_str) == Some("events.subscribe") {
            let Some(id) = id else {
                let response = error_frame(
                    None,
                    NexusError::new(ErrorCode::InvalidArgument, "A request id is required"),
                );
                let _ = send_async(&response_tx, response).await;
                continue;
            };
            let types = match parse_events_subscribe_params(&value) {
                Ok(types) => types,
                Err(error) => {
                    let response = error_frame(Some(id), error);
                    let _ = send_async(&response_tx, response).await;
                    continue;
                }
            };
            if !subscribed {
                let receiver = events.subscribe();
                let dropped = Arc::clone(&dropped_events);
                let sender = event_tx.clone();
                let principal = context.principal.clone();
                event_pumps.push(tokio::spawn(async move {
                    event_pump(receiver, types, sender, dropped, principal).await;
                }));
                subscribed = true;
            }
            let result = json!({ "subscribed": true });
            let response = serialize_result_frame(id, result);
            let _ = send_async(&response_tx, response).await;
            continue;
        }

        let rpc_request: RpcRequest = match serde_json::from_value(value) {
            Ok(request) => request,
            Err(error) => {
                let response = error_frame(
                    id,
                    NexusError::new(
                        ErrorCode::InvalidArgument,
                        format!("The request does not match the NEXUS protocol: {error}"),
                    ),
                );
                let _ = send_async(&response_tx, response).await;
                continue;
            }
        };
        if matches!(rpc_request.request, Request::SessionHello(_)) {
            let response = error_frame(
                Some(rpc_request.id),
                NexusError::new(
                    ErrorCode::InvalidArgument,
                    "session.hello is only allowed as the first message",
                ),
            );
            let _ = send_async(&response_tx, response).await;
            continue;
        }

        crate::logging::log_request(&context.principal, &rpc_request.request);

        let request_handler = Arc::clone(&handler);
        let request_context = context.clone();
        let request_sender = response_tx.clone();
        tokio::spawn(async move {
            let response = request_handler
                .handle(&request_context, rpc_request.request)
                .await;
            let frame = match response {
                Ok(response) => match response.into_result() {
                    Ok(result) => serialize_result_frame(rpc_request.id, result),
                    Err(error) => error_frame(
                        Some(rpc_request.id),
                        NexusError::new(
                            ErrorCode::Internal,
                            format!("The server could not serialize the response: {error}"),
                        ),
                    ),
                },
                Err(error) => error_frame(Some(rpc_request.id), error),
            };
            let _ = request_sender.send(frame).await;
        });
    }

    let _ = close_tx.send(true);
    for pump in event_pumps {
        pump.abort();
    }
    writer_task.abort();
    let _ = writer_task.await;
    drop(reader);
}

async fn send_handshake_error(
    pipe: &mut NamedPipeServer,
    id: Option<RpcId>,
    error: NexusError,
) -> Result<(), PipeError> {
    let frame = error_frame(id, error);
    framing::write_frame(pipe, &frame).await
}

async fn send_async(sender: &mpsc::Sender<Vec<u8>>, frame: Vec<u8>) -> Result<(), PipeError> {
    sender.send(frame).await.map_err(|_| PipeError::Closed)
}

async fn write_loop<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut responses: mpsc::Receiver<Vec<u8>>,
    mut events: mpsc::Receiver<Vec<u8>>,
    mut close: watch::Receiver<bool>,
) -> Result<(), PipeError> {
    loop {
        tokio::select! {
            changed = close.changed() => {
                if changed.is_err() || *close.borrow() {
                    break;
                }
            }
            Some(frame) = responses.recv() => {
                framing::write_frame(&mut writer, &frame).await?;
            }
            Some(frame) = events.recv() => {
                framing::write_frame(&mut writer, &frame).await?;
            }
        }
    }
    Ok(())
}

async fn event_pump(
    mut receiver: broadcast::Receiver<Event>,
    filter: Option<Vec<String>>,
    sender: mpsc::Sender<Vec<u8>>,
    dropped_events: Arc<AtomicU64>,
    principal: Principal,
) {
    loop {
        let event = match receiver.recv().await {
            Ok(event) => event,
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => break,
        };
        if !event_visible_to(&principal, &event) {
            continue;
        }
        if let Some(types) = &filter {
            let event_name = serde_json::to_value(&event).ok().and_then(|value| {
                value
                    .get("event")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            });
            if let Some(name) = event_name
                && !types.iter().any(|allowed| allowed == &name)
            {
                continue;
            }
        }
        let notification = json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": event,
        });
        let Ok(payload) = serde_json::to_vec(&notification) else {
            continue;
        };
        if payload.len() > MAX_MESSAGE_SIZE as usize {
            let total = dropped_events.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::warn!(
                dropped_events = total,
                "dropping oversized event notification"
            );
            continue;
        }
        match sender.try_send(payload) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                let total = dropped_events.fetch_add(1, Ordering::Relaxed) + 1;
                tracing::warn!(
                    dropped_events = total,
                    "dropping event for a slow pipe client"
                );
            }
            Err(mpsc::error::TrySendError::Closed(_)) => break,
        }
    }
}

/// AI stream events carry model answers about file contents; like `ai.chat` itself they go only
/// to `user:desktop` sessions (S7-03, SECURITY.md 8).
fn event_visible_to(principal: &Principal, event: &Event) -> bool {
    match event {
        Event::AiChunk { .. } | Event::AiDone { .. } | Event::AiError { .. } => {
            *principal == Principal::UserDesktop
        }
        _ => true,
    }
}

fn request_id(value: &Value) -> Option<RpcId> {
    value
        .get("id")
        .and_then(|id| serde_json::from_value::<RpcId>(id.clone()).ok())
}

fn parse_events_subscribe_params(value: &Value) -> Result<Option<Vec<String>>, NexusError> {
    let invalid = || {
        NexusError::new(
            ErrorCode::InvalidArgument,
            "events.subscribe accepts only an optional types array of strings",
        )
    };
    let Some(object) = value.as_object() else {
        return Err(invalid());
    };
    for key in object.keys() {
        if !matches!(key.as_str(), "jsonrpc" | "id" | "method" | "params") {
            return Err(invalid());
        }
    }
    let Some(params) = object.get("params") else {
        return Ok(None);
    };
    let Some(params) = params.as_object() else {
        return Err(invalid());
    };
    for key in params.keys() {
        if key != "types" {
            return Err(invalid());
        }
    }
    match params.get("types") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => {
            let mut types = Vec::with_capacity(items.len());
            for item in items {
                let Some(text) = item.as_str() else {
                    return Err(invalid());
                };
                types.push(text.to_owned());
            }
            Ok(Some(types))
        }
        Some(_) => Err(invalid()),
    }
}

fn validate_protocol_version(version: &str) -> Result<(), NexusError> {
    let mut parts = version.split('.');
    let major = parts.next().and_then(|part| part.parse::<u16>().ok());
    let minor = parts.next().and_then(|part| part.parse::<u16>().ok());
    let (Some(major), Some(_minor), None) = (major, minor, parts.next()) else {
        return Err(NexusError::new(
            ErrorCode::InvalidArgument,
            "protocol_version must have the form MAJOR.MINOR",
        ));
    };
    if major != nexus_protocol::PROTOCOL_VERSION.0 {
        return Err(NexusError::new(
            ErrorCode::UnsupportedVersion,
            "The protocol major version is not supported",
        ));
    }
    Ok(())
}

fn error_frame(id: Option<RpcId>, error: NexusError) -> Vec<u8> {
    let response = RpcErrorResponse {
        jsonrpc: JsonRpcVersion::V2,
        id,
        error: RpcError::from(error),
    };
    serde_json::to_vec(&response).unwrap_or_else(|_| {
        br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"Serialization failed"}}"#
            .to_vec()
    })
}

fn serialize_result_frame(id: RpcId, result: Value) -> Vec<u8> {
    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(id),
        result,
    };
    serde_json::to_vec(&response).unwrap_or_else(|_| {
        error_frame(
            None,
            NexusError::new(
                ErrorCode::Internal,
                "The server could not serialize a response",
            ),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use nexus_protocol::{Event, Principal, RootId};
    use tokio::sync::{broadcast, mpsc};

    use super::event_pump;

    #[tokio::test]
    async fn event_pump_drops_events_when_the_connection_buffer_is_full() {
        let (broadcast_tx, _) = broadcast::channel(32);
        let (sender, _receiver) = mpsc::channel(1);
        let dropped = Arc::new(AtomicU64::new(0));
        let task = tokio::spawn(event_pump(
            broadcast_tx.subscribe(),
            None,
            sender,
            Arc::clone(&dropped),
            Principal::UserDesktop,
        ));

        for index in 0..10 {
            let _ = broadcast_tx.send(Event::IndexChanged {
                root_id: RootId::new(),
                rel_path: format!("docs-{index}"),
            });
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while dropped.load(Ordering::Relaxed) == 0 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(
            dropped.load(Ordering::Relaxed) >= 1,
            "the event pump must drop events instead of blocking"
        );
        task.abort();
    }

    #[tokio::test]
    async fn ai_stream_events_reach_only_desktop_sessions() {
        for (principal, expect_ai) in [
            (Principal::UserDesktop, true),
            (Principal::UserCli, false),
            (Principal::Agent("coding".to_owned()), false),
            (Principal::AiWorkspace, false),
        ] {
            let (broadcast_tx, _) = broadcast::channel(32);
            let (sender, mut receiver) = mpsc::channel(32);
            let task = tokio::spawn(event_pump(
                broadcast_tx.subscribe(),
                None,
                sender,
                Arc::new(AtomicU64::new(0)),
                principal.clone(),
            ));
            for event in [
                Event::AiChunk {
                    request_id: "req-1".to_owned(),
                    delta: "secret-answer".to_owned(),
                },
                Event::AiDone {
                    request_id: "req-1".to_owned(),
                    usage: None,
                },
                Event::AiError {
                    request_id: "req-1".to_owned(),
                    code: "CANCELLED".to_owned(),
                    message: "cancelled".to_owned(),
                },
                Event::IndexChanged {
                    root_id: RootId::new(),
                    rel_path: "marker-last".to_owned(),
                },
            ] {
                let _ = broadcast_tx.send(event);
            }
            let mut names = Vec::new();
            loop {
                let frame = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
                    .await
                    .expect("event within two seconds")
                    .expect("open channel");
                let value: serde_json::Value = serde_json::from_slice(&frame).unwrap();
                let name = value["params"]["event"].as_str().unwrap().to_owned();
                let last = name == "index.changed";
                names.push(name);
                if last {
                    break;
                }
            }
            let ai_seen = names.iter().any(|name| name.starts_with("ai."));
            assert_eq!(ai_seen, expect_ai, "{principal:?}: {names:?}");
            if expect_ai {
                assert_eq!(names.len(), 4, "{principal:?}: {names:?}");
            }
            task.abort();
        }
    }
}
