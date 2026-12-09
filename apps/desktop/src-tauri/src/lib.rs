//! Tauri host for the NEXUS FS desktop application.
//!
//! The host owns one [`Core`] and exposes exactly one command, `nexus_call`. The command accepts
//! the JSON-RPC envelope from API.md 2, deserializes the inner [`Request`], and forwards it through
//! [`InProcessTransport`] with the fixed `user:desktop` principal. The transport and the core are
//! connected by the local [`CoreHandler`] adapter so that `nexus-ipc` stays independent of
//! `nexus-core` (ARCHITECTURE.md 3.1).

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::sync::Arc;

use nexus_core::{Core, CoreConfig};
use nexus_ipc::{Handler, InProcessTransport, ResponseFuture, Transport};
use nexus_protocol::{
    ClientInfo, ErrorCode, JsonRpcVersion, NexusError, Principal, Request, RequestContext,
    Response, RpcError, RpcErrorResponse, RpcId, RpcRequest, RpcResponse, SessionId,
};
use serde_json::{Value, json};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

/// Client name reported in the request context (display only).
const CLIENT_NAME: &str = "nexus-desktop";

/// Tauri event through which the host forwards the events of `Core::subscribe`.
const EVENT_CHANNEL: &str = "nexus://event";

/// Host state shared by all commands.
///
/// When the core cannot start (for example because the data folder is not writable), the host stays
/// alive and stores the reason instead of aborting. The frontend then shows the message and every
/// `nexus_call` answers with `INTERNAL` (S2-08).
pub struct AppState {
    handler: Option<Arc<dyn Handler>>,
    session_id: SessionId,
    startup_error: Option<String>,
}

impl AppState {
    fn ready(handler: Arc<dyn Handler>, session_id: SessionId) -> Self {
        Self {
            handler: Some(handler),
            session_id,
            startup_error: None,
        }
    }

    fn failed(message: impl Into<String>) -> Self {
        Self {
            handler: None,
            session_id: SessionId::new(),
            startup_error: Some(message.into()),
        }
    }
}

/// Connects the core to the transport handler trait.
struct CoreHandler(Arc<Core>);

impl Handler for CoreHandler {
    fn handle<'a>(&'a self, context: &'a RequestContext, request: Request) -> ResponseFuture<'a> {
        Box::pin(self.0.handle(context, request))
    }
}

fn request_id(value: &Value) -> Option<RpcId> {
    value
        .get("id")
        .and_then(|id| serde_json::from_value::<RpcId>(id.clone()).ok())
}

fn error_response(id: Option<RpcId>, error: NexusError) -> Value {
    let response = RpcErrorResponse {
        jsonrpc: JsonRpcVersion::V2,
        id,
        error: RpcError::from(error),
    };

    serde_json::to_value(response).unwrap_or_else(|_| {
        json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": {
                "code": nexus_protocol::NEXUS_ERROR_CODE,
                "message": "The desktop host could not serialize an error response."
            }
        })
    })
}

fn invalid_argument(id: Option<RpcId>, message: impl Into<String>) -> Value {
    error_response(id, NexusError::new(ErrorCode::InvalidArgument, message))
}

fn serialize_result(id: RpcId, response: Response) -> Value {
    let result = match response.into_result() {
        Ok(value) => value,
        Err(error) => {
            return error_response(
                Some(id),
                NexusError::new(
                    ErrorCode::Internal,
                    format!("The desktop host could not serialize the response: {error}"),
                ),
            );
        }
    };

    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(id.clone()),
        result,
    };

    serde_json::to_value(response).unwrap_or_else(|_| {
        error_response(
            Some(id),
            NexusError::new(
                ErrorCode::Internal,
                "The desktop host could not serialize the response envelope.",
            ),
        )
    })
}

/// Handles one `nexus_call` value.
///
/// Kept separate from the Tauri wrapper so the protocol path can be tested without a running
/// application.
async fn handle_request(handler: Arc<dyn Handler>, session_id: SessionId, request: Value) -> Value {
    let id = request_id(&request);

    let rpc_request = match serde_json::from_value::<RpcRequest>(request) {
        Ok(rpc_request) => rpc_request,
        Err(error) => {
            return invalid_argument(
                id,
                format!("The request does not match the NEXUS protocol: {error}"),
            );
        }
    };

    let context = RequestContext::new(
        Principal::UserDesktop,
        session_id,
        ClientInfo::new(CLIENT_NAME, env!("CARGO_PKG_VERSION")),
    );
    let transport = InProcessTransport::new(handler, context);
    match transport.call(rpc_request.request).await {
        Ok(response) => serialize_result(rpc_request.id, response),
        Err(error) => error_response(Some(rpc_request.id), error),
    }
}

/// Routes one request to the core, or answers with the stored startup error.
async fn handle_app_request(state: &AppState, request: Value) -> Value {
    match &state.handler {
        Some(handler) => handle_request(Arc::clone(handler), state.session_id, request).await,
        None => {
            let message = state
                .startup_error
                .clone()
                .unwrap_or_else(|| "NEXUS FS could not start.".to_string());
            error_response(
                request_id(&request),
                NexusError::new(ErrorCode::Internal, message),
            )
        }
    }
}

/// The frontend-facing command: forward one protocol request to the core.
#[tauri::command]
async fn nexus_call(state: State<'_, AppState>, request: Value) -> Result<Value, &'static str> {
    Ok(handle_app_request(state.inner(), request).await)
}

/// Converts the dialog result into a path the frontend can pass to `roots.add`.
///
/// A cancelled dialog yields `None`. Kept separate from the Tauri wrapper so the mapping can be
/// tested without opening a window (S2-08).
fn folder_path(selection: Option<FilePath>) -> Option<String> {
    selection
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
}

/// Opens the native Windows folder dialog and returns the selected folder.
///
/// Only the host may use the dialog plugin; the frontend receives the path through this command and
/// then calls `roots.add` (D-131).
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    folder_path(app.dialog().file().blocking_pick_folder())
}

/// Reports why the core could not start, or `None` when it is running.
#[tauri::command]
fn startup_error(state: State<'_, AppState>) -> Option<String> {
    state.startup_error.clone()
}

/// Starts the desktop application.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = match CoreConfig::from_env(env!("CARGO_PKG_VERSION")) {
                Ok(config) => match tauri::async_runtime::block_on(Core::start(config)) {
                    Ok(core) => {
                        let core = Arc::new(core);
                        let mut events = core.subscribe();
                        let window = app.handle().clone();
                        tauri::async_runtime::spawn(async move {
                            loop {
                                match events.recv().await {
                                    Ok(event) => {
                                        let _ = window.emit(EVENT_CHANNEL, event);
                                    }
                                    // A slow frontend may miss events, but must keep receiving.
                                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                                }
                            }
                        });
                        let handler: Arc<dyn Handler> = Arc::new(CoreHandler(core));
                        AppState::ready(handler, SessionId::new())
                    }
                    Err(error) => AppState::failed(format!(
                        "NEXUS FS could not open its data folder. Choose a writable folder or set NEXUS_DATA_DIR. ({error})"
                    )),
                },
                Err(error) => AppState::failed(format!(
                    "NEXUS FS could not determine its data folder. Set NEXUS_DATA_DIR to a writable folder. ({error})"
                )),
            };
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            nexus_call,
            pick_folder,
            startup_error
        ])
        .run(tauri::generate_context!())
        .expect("error while running the NEXUS FS desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends one request to a core with an empty database in a temporary folder.
    async fn call(request: Value) -> Value {
        let temp = tempfile::tempdir().expect("temp folder");
        let core = Core::start(CoreConfig::new("0.1.0-test", temp.path()))
            .await
            .expect("test core starts");
        let core = Arc::new(core);
        let handler = Arc::new(CoreHandler(Arc::clone(&core)));
        let response = handle_request(handler, SessionId::new(), request).await;
        core.shutdown().await;
        temp.close().expect("temp folder is deleted");
        response
    }

    fn status_request(id: u64) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "system.status",
            "params": {}
        })
    }

    #[tokio::test]
    async fn nexus_call_returns_status_for_a_valid_request() {
        let response = call(status_request(1)).await;

        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["server_version"], "0.1.0-test");
        assert_eq!(response["result"]["protocol_version"], "1.0");
        assert_eq!(response["result"]["roots_online"], 0);
        assert_eq!(response["result"]["roots_total"], 0);
        assert!(response.get("error").is_none());
    }

    #[tokio::test]
    async fn nexus_call_returns_results_and_errors_of_the_core() {
        let request = json!({ "jsonrpc": "2.0", "id": 2, "method": "roots.list", "params": {} });
        let response = call(request).await;
        assert_eq!(
            response,
            json!({ "jsonrpc": "2.0", "id": 2, "result": { "roots": [] } })
        );

        let request = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "roots.add",
            "params": { "path": "C:\\Windows" }
        });
        let response = call(request).await;
        assert_eq!(response["id"], 3);
        let data = &response["error"]["data"];
        assert_eq!(data["nexus_code"], "INVALID_ARGUMENT");
        assert_eq!(data["details"]["reason"], "system_folder");
    }

    #[tokio::test]
    async fn nexus_call_rejects_an_unknown_method_with_invalid_argument() {
        let request = json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "unknown.method",
            "params": {}
        });

        let response = call(request).await;

        assert_eq!(response["id"], 7);
        assert_eq!(response["error"]["code"], nexus_protocol::NEXUS_ERROR_CODE);
        assert_eq!(response["error"]["data"]["nexus_code"], "INVALID_ARGUMENT");
        assert_eq!(response["error"]["data"]["retryable"], false);
    }

    #[tokio::test]
    async fn nexus_call_rejects_unknown_parameters_with_invalid_argument() {
        let request = json!({
            "jsonrpc": "2.0",
            "id": "status-1",
            "method": "system.status",
            "params": { "unexpected": true }
        });

        let response = call(request).await;

        assert_eq!(response["id"], "status-1");
        assert_eq!(response["error"]["data"]["nexus_code"], "INVALID_ARGUMENT");
    }

    #[tokio::test]
    async fn nexus_call_reports_invalid_argument_for_a_broken_envelope() {
        let request = json!({
            "jsonrpc": "1.0",
            "id": 11,
            "method": "system.status",
            "params": {}
        });

        let response = call(request).await;

        assert_eq!(response["id"], 11);
        assert_eq!(response["error"]["data"]["nexus_code"], "INVALID_ARGUMENT");
    }

    #[tokio::test]
    async fn a_startup_error_is_reported_to_the_frontend() {
        let state = AppState::failed(
            "NEXUS FS could not open its data folder. Choose a writable folder or set NEXUS_DATA_DIR.",
        );

        let response = handle_app_request(&state, status_request(9)).await;

        assert_eq!(response["id"], 9);
        assert_eq!(response["error"]["data"]["nexus_code"], "INTERNAL");
        assert_eq!(
            response["error"]["message"],
            "NEXUS FS could not open its data folder. Choose a writable folder or set NEXUS_DATA_DIR."
        );
    }

    #[test]
    fn a_cancelled_folder_dialog_returns_no_path() {
        assert_eq!(folder_path(None), None);
    }

    #[test]
    fn a_selected_folder_is_returned_as_text() {
        let temp = tempfile::tempdir().expect("temp folder");
        let selected = folder_path(Some(FilePath::Path(temp.path().to_path_buf())));

        assert_eq!(
            selected.as_deref(),
            Some(temp.path().to_string_lossy().as_ref())
        );
        temp.close().expect("temp folder is deleted");
    }
}
