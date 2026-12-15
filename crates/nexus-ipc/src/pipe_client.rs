//! Windows named-pipe client for the NEXUS protocol (ARCHITECTURE.md 4, SECURITY.md 12).
//!
//! The client verifies the server process with `GetNamedPipeServerProcessId` and
//! `QueryFullProcessImageNameW` against an expected executable path before it sends requests.
//! There is deliberately no environment-variable switch that skips this check.

use std::collections::HashMap;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nexus_protocol::{
    ErrorCode, Event, JsonRpcVersion, NexusError, Request, Response, RpcErrorResponse, RpcId,
    RpcRequest,
};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

use crate::framing::{self, MAX_MESSAGE_SIZE};
use crate::security;
use crate::{PipeError, ResponseFuture, Transport};

/// Capacity of the client-side event broadcast channel.
const CLIENT_EVENT_BUFFER: usize = 256;

enum PendingResponse {
    Typed {
        method: &'static str,
        sender: oneshot::Sender<Result<Response, NexusError>>,
    },
    Raw {
        sender: oneshot::Sender<Result<Value, NexusError>>,
    },
}

struct ConnectionState {
    closed: bool,
    entries: HashMap<u64, PendingResponse>,
}

struct ClientInner {
    outgoing: mpsc::UnboundedSender<Vec<u8>>,
    pending: Mutex<ConnectionState>,
    next_id: AtomicU64,
    events: broadcast::Sender<Event>,
}

impl ClientInner {
    fn lock_pending(&self) -> std::sync::MutexGuard<'_, ConnectionState> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn send_typed(
        &self,
        request: Request,
        method: &'static str,
    ) -> Result<oneshot::Receiver<Result<Response, NexusError>>, NexusError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let rpc = RpcRequest {
            jsonrpc: JsonRpcVersion::V2,
            id: RpcId::Number(id),
            request,
        };
        let payload = serde_json::to_vec(&rpc).map_err(|error| {
            NexusError::new(
                ErrorCode::Internal,
                format!("The client could not serialize the request: {error}"),
            )
        })?;
        let (sender, receiver) = oneshot::channel();
        self.send_payload(id, payload, PendingResponse::Typed { method, sender })?;
        Ok(receiver)
    }

    fn send_raw(
        &self,
        method: &'static str,
        params: Value,
    ) -> Result<oneshot::Receiver<Result<Value, NexusError>>, NexusError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let payload = serde_json::to_vec(&request).map_err(|error| {
            NexusError::new(
                ErrorCode::Internal,
                format!("The client could not serialize the request: {error}"),
            )
        })?;
        let (sender, receiver) = oneshot::channel();
        self.send_payload(id, payload, PendingResponse::Raw { sender })?;
        Ok(receiver)
    }

    fn send_payload(
        &self,
        id: u64,
        payload: Vec<u8>,
        pending: PendingResponse,
    ) -> Result<(), NexusError> {
        if payload.len() > MAX_MESSAGE_SIZE as usize {
            return Err(NexusError::new(
                ErrorCode::TooLarge,
                "The request exceeds the 16 MiB pipe message limit",
            ));
        }
        {
            let mut state = self.lock_pending();
            if state.closed {
                return Err(connection_closed());
            }
            state.entries.insert(id, pending);
        }
        if self.outgoing.send(payload).is_err() {
            let error = connection_closed();
            self.close_and_fail(&error);
            return Err(error);
        }
        Ok(())
    }

    fn close_and_fail(&self, error: &NexusError) {
        let entries = {
            let mut state = self.lock_pending();
            state.closed = true;
            std::mem::take(&mut state.entries)
        };
        for entry in entries.into_values() {
            match entry {
                PendingResponse::Typed { sender, .. } => {
                    let _ = sender.send(Err(error.clone()));
                }
                PendingResponse::Raw { sender } => {
                    let _ = sender.send(Err(error.clone()));
                }
            }
        }
    }
}

fn connection_closed() -> NexusError {
    NexusError::new(
        ErrorCode::IoError,
        "The connection to the NEXUS pipe server is closed",
    )
}

/// A connected and verified client for one named-pipe server instance.
pub struct PipeClient {
    inner: Arc<ClientInner>,
    reader_task: JoinHandle<()>,
    writer_task: JoinHandle<()>,
}

impl std::fmt::Debug for PipeClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PipeClient").finish_non_exhaustive()
    }
}

impl Drop for PipeClient {
    fn drop(&mut self) {
        self.reader_task.abort();
        self.writer_task.abort();
    }
}

impl PipeClient {
    /// Connects to the pipe derived from the current user SID and `NEXUS_DATA_DIR` and verifies
    /// that the server executable is `expected_server`.
    ///
    /// The expected path is compared lexically normalized and case-insensitively. There is no
    /// environment switch to skip the check.
    ///
    /// # Errors
    /// Returns an error when the pipe cannot be opened, the server process cannot be inspected,
    /// or the server executable differs from `expected_server`.
    pub async fn connect(expected_server: &Path) -> Result<Self, PipeError> {
        let pipe_name = security::pipe_name()?;
        Self::connect_to(&pipe_name, expected_server).await
    }

    /// Connects to an explicit pipe name and verifies the server executable.
    ///
    /// # Errors
    /// Same as [`PipeClient::connect`].
    pub async fn connect_to(pipe_name: &str, expected_server: &Path) -> Result<Self, PipeError> {
        let client = open_pipe(pipe_name).await?;
        verify_server_process(&client, expected_server)?;

        let (reader, writer) = tokio::io::split(client);
        let (outgoing, outgoing_rx) = mpsc::unbounded_channel();
        let (events, _) = broadcast::channel(CLIENT_EVENT_BUFFER);
        let inner = Arc::new(ClientInner {
            outgoing,
            pending: Mutex::new(ConnectionState {
                closed: false,
                entries: HashMap::new(),
            }),
            next_id: AtomicU64::new(1),
            events,
        });
        let writer_inner = Arc::clone(&inner);
        let writer_task = tokio::spawn(async move {
            writer_loop(writer, outgoing_rx).await;
            writer_inner.close_and_fail(&connection_closed());
        });
        let reader_inner = Arc::clone(&inner);
        let reader_task = tokio::spawn(async move {
            reader_loop(reader, reader_inner).await;
        });

        Ok(Self {
            inner,
            reader_task,
            writer_task,
        })
    }

    /// Connects to the pipe and starts `nexusd.exe` next to this executable when needed
    /// (ARCHITECTURE.md 4.4, S6-02).
    ///
    /// # Errors
    /// Returns the last connection error when the server cannot be reached after the retries,
    /// or the error of starting the server process.
    pub async fn connect_or_spawn() -> Result<Self, PipeError> {
        crate::launcher::connect_or_spawn().await
    }

    /// Returns a subscription to events sent by the server after `subscribe_events`.
    #[must_use]
    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }

    /// Subscribes this connection to server events (`events.subscribe`).
    ///
    /// # Errors
    /// Returns the protocol error when the server rejects the subscription or the connection is
    /// closed.
    pub async fn subscribe_events(&self) -> Result<(), NexusError> {
        let receiver = self.inner.send_raw("events.subscribe", json!({}))?;
        let result = receiver.await.map_err(|_| connection_closed())??;
        if result.get("subscribed").and_then(Value::as_bool) != Some(true) {
            return Err(NexusError::new(
                ErrorCode::Internal,
                "The server did not confirm the event subscription",
            ));
        }
        Ok(())
    }
}

impl Transport for PipeClient {
    fn call(&self, request: Request) -> ResponseFuture<'_> {
        let method = request.method_name();
        let result = self.inner.send_typed(request, method);
        Box::pin(async move {
            match result {
                Ok(receiver) => receiver.await.map_err(|_| connection_closed())?,
                Err(error) => Err(error),
            }
        })
    }
}

async fn open_pipe(pipe_name: &str) -> Result<NamedPipeClient, PipeError> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut attempts = 0;
    loop {
        match ClientOptions::new().open(pipe_name) {
            Ok(client) => return Ok(client),
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 100 => {
                attempts += 1;
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            Err(error) => return Err(PipeError::Io(error)),
        }
    }
}

async fn writer_loop<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut outgoing: mpsc::UnboundedReceiver<Vec<u8>>,
) {
    while let Some(payload) = outgoing.recv().await {
        if framing::write_frame(&mut writer, &payload).await.is_err() {
            break;
        }
    }
}

async fn reader_loop<R: AsyncRead + Unpin>(mut reader: R, inner: Arc<ClientInner>) {
    while let Ok(Some(payload)) = framing::read_frame(&mut reader).await {
        handle_incoming(&inner, &payload);
    }
    inner.close_and_fail(&connection_closed());
}

fn handle_incoming(inner: &ClientInner, payload: &[u8]) {
    let Ok(value) = serde_json::from_slice::<Value>(payload) else {
        return;
    };
    if value.get("method").and_then(Value::as_str) == Some("event") {
        if let Some(params) = value.get("params")
            && let Ok(event) = serde_json::from_value::<Event>(params.clone())
        {
            let _ = inner.events.send(event);
        }
        return;
    }
    let Some(id) = value.get("id").and_then(Value::as_u64) else {
        return;
    };
    let pending = inner.lock_pending().entries.remove(&id);
    let Some(pending) = pending else {
        return;
    };
    if value.get("error").is_some() {
        let error = parse_error_response(&value);
        deliver_error(pending, error);
        return;
    }
    let Some(result) = value.get("result").cloned() else {
        deliver_error(
            pending,
            NexusError::new(
                ErrorCode::Internal,
                "The response has neither result nor error",
            ),
        );
        return;
    };
    match pending {
        PendingResponse::Typed { method, sender } => {
            let tagged = json!({ "method": method, "result": result });
            let parsed = serde_json::from_value::<Response>(tagged).map_err(|error| {
                NexusError::new(
                    ErrorCode::Internal,
                    format!("The server returned an unexpected response: {error}"),
                )
            });
            let _ = sender.send(parsed);
        }
        PendingResponse::Raw { sender } => {
            let _ = sender.send(Ok(result));
        }
    }
}

fn deliver_error(pending: PendingResponse, error: NexusError) {
    match pending {
        PendingResponse::Typed { sender, .. } => {
            let _ = sender.send(Err(error));
        }
        PendingResponse::Raw { sender } => {
            let _ = sender.send(Err(error));
        }
    }
}

fn parse_error_response(value: &Value) -> NexusError {
    let parsed = serde_json::from_value::<RpcErrorResponse>(value.clone());
    match parsed {
        Ok(response) => match response.error.data {
            Some(data) => NexusError {
                code: data.nexus_code,
                message: response.error.message,
                details: data.details,
                retryable: data.retryable,
            },
            None => NexusError::new(ErrorCode::Internal, response.error.message),
        },
        Err(_) => NexusError::new(ErrorCode::Internal, "The server returned an invalid error"),
    }
}

struct OwnedProcess(HANDLE);

impl Drop for OwnedProcess {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the process handle is owned by this wrapper and closed exactly once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

fn verify_server_process(
    client: &NamedPipeClient,
    expected_server: &Path,
) -> Result<(), PipeError> {
    let pipe_handle = HANDLE(client.as_raw_handle());
    let mut process_id = 0_u32;
    // SAFETY: the pipe handle is valid for the lifetime of `client`; `process_id` is writable.
    unsafe { GetNamedPipeServerProcessId(pipe_handle, &mut process_id)? };
    // SAFETY: the process id was returned by Windows for the connected pipe server.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id)? };
    let process = OwnedProcess(process);

    let mut buffer = vec![0_u16; 32_768];
    let mut length = u32::try_from(buffer.len())
        .map_err(|_| PipeError::Protocol("image path buffer is too long".to_owned()))?;
    // SAFETY: the buffer and length are valid; Windows writes a null-terminated path up to length.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )?
    };
    let actual = String::from_utf16_lossy(&buffer[..length as usize]);
    let expected_normalized = security::normalize_windows_path(expected_server)?;
    let actual_normalized = security::normalize_windows_path(Path::new(&actual))?;
    if expected_normalized != actual_normalized {
        return Err(PipeError::UnexpectedServer {
            expected: expected_normalized,
            actual: actual_normalized,
        });
    }
    Ok(())
}
