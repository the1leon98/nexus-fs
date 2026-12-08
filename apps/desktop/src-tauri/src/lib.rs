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
use tauri::{Manager, State};

/// Client name reported in the request context (display only).
const CLIENT_NAME: &str = "nexus-desktop";

/// Host state shared by all `nexus_call` invocations.
pub struct AppState {
    handler: Arc<dyn Handler>,
    session_id: SessionId,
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

/// The single frontend-facing command: forward one protocol request to the core.
#[tauri::command]
async fn nexus_call(state: State<'_, AppState>, request: Value) -> Result<Value, &'static str> {
    let handler = Arc::clone(&state.handler);
    let session_id = state.session_id;
    Ok(handle_request(handler, session_id, request).await)
}

/// Starts the desktop application.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let config = CoreConfig::from_env(env!("CARGO_PKG_VERSION"))?;
            let core = Arc::new(tauri::async_runtime::block_on(Core::start(config))?);
            let handler: Arc<dyn Handler> = Arc::new(CoreHandler(core));
            app.manage(AppState {
                handler,
                session_id: SessionId::new(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![nexus_call])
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
}
