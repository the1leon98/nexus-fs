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

/// Setting in which the host stores size, position and "maximized" (S6-00).
const WINDOW_STATE_KEY: &str = "ui.window_state";

/// Smallest window the design allows (`size.min-window` in design/tokens.json).
const MIN_WINDOW_WIDTH: u32 = 960;
const MIN_WINDOW_HEIGHT: u32 = 600;
/// A stored size above this is treated as damaged, not as a window.
const MAX_WINDOW_DIMENSION: u32 = 10_000;
/// A stored position may be far outside, for example on a monitor that is unplugged now.
const MAX_WINDOW_COORDINATE: i32 = 100_000;
/// How much of a window must be on a monitor before it counts as visible there.
const MIN_VISIBLE: i32 = 80;

/// Size, position and state of the main window as stored in `ui.window_state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowGeometry {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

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

/// Turns a window state into the text that `ui.window_state` stores.
fn window_state_text(geometry: &WindowGeometry) -> String {
    json!({
        "x": geometry.x,
        "y": geometry.y,
        "width": geometry.width,
        "height": geometry.height,
        "maximized": geometry.maximized,
    })
    .to_string()
}

/// Reads a stored window state; damaged values yield `None` and the window keeps its default.
fn parse_window_state(text: &str) -> Option<WindowGeometry> {
    if text.trim().is_empty() {
        return None;
    }
    let value: Value = serde_json::from_str(text).ok()?;
    let number = |key: &str| value.get(key).and_then(Value::as_i64);
    let x = i32::try_from(number("x")?).ok()?;
    let y = i32::try_from(number("y")?).ok()?;
    let width = u32::try_from(number("width")?).ok()?;
    let height = u32::try_from(number("height")?).ok()?;
    if x.unsigned_abs() > MAX_WINDOW_COORDINATE.unsigned_abs()
        || y.unsigned_abs() > MAX_WINDOW_COORDINATE.unsigned_abs()
        || !(MIN_WINDOW_WIDTH..=MAX_WINDOW_DIMENSION).contains(&width)
        || !(MIN_WINDOW_HEIGHT..=MAX_WINDOW_DIMENSION).contains(&height)
    {
        return None;
    }
    Some(WindowGeometry {
        x,
        y,
        width,
        height,
        maximized: value
            .get("maximized")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// A monitor rectangle in physical pixels.
type MonitorRect = (i32, i32, u32, u32);

/// Whether enough of the window is on one of the monitors to be usable.
fn visible_on_a_monitor(geometry: &WindowGeometry, monitors: &[MonitorRect]) -> bool {
    let right = i64::from(geometry.x) + i64::from(geometry.width);
    let bottom = i64::from(geometry.y) + i64::from(geometry.height);
    monitors.iter().any(|&(left, top, width, height)| {
        let overlap_x = (right.min(i64::from(left) + i64::from(width))
            - i64::from(left).max(i64::from(geometry.x)))
        .max(0);
        let overlap_y = (bottom.min(i64::from(top) + i64::from(height))
            - i64::from(top).max(i64::from(geometry.y)))
        .max(0);
        overlap_x >= i64::from(MIN_VISIBLE) && overlap_y >= i64::from(MIN_VISIBLE)
    })
}

/// Reads the window state through the same protocol call the frontend uses (S6-03 swaps only the
/// transport).
async fn load_window_state(
    handler: Arc<dyn Handler>,
    session_id: SessionId,
) -> Option<WindowGeometry> {
    let request = json!({
        "jsonrpc": "2.0",
        "id": "window-state-get",
        "method": "settings.get",
        "params": { "keys": [WINDOW_STATE_KEY] },
    });
    let response = handle_request(handler, session_id, request).await;
    let text = response
        .get("result")
        .and_then(|result| result.get("settings"))
        .and_then(Value::as_array)
        .and_then(|settings| settings.first())
        .and_then(|setting| setting.get("value"))
        .and_then(Value::as_str)?;
    parse_window_state(text)
}

/// Stores the window state through the same protocol call the frontend uses.
async fn save_window_state(
    handler: Arc<dyn Handler>,
    session_id: SessionId,
    geometry: &WindowGeometry,
) {
    let request = json!({
        "jsonrpc": "2.0",
        "id": "window-state-set",
        "method": "settings.set",
        "params": { "key": WINDOW_STATE_KEY, "value": window_state_text(geometry) },
    });
    let response = handle_request(handler, session_id, request).await;
    if response.get("error").is_some() {
        eprintln!("nexus: the window state could not be stored");
    }
}

/// Reads the geometry of a live window, without trusting a maximized window to be restorable.
fn geometry_of(window: &tauri::WebviewWindow) -> Option<WindowGeometry> {
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let maximized = window.is_maximized().unwrap_or(false);
    Some(WindowGeometry {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized,
    })
}

/// Applies a stored state, or centers the window when it would not appear on any monitor.
fn apply_window_state(window: &tauri::WebviewWindow, geometry: Option<WindowGeometry>) {
    let monitors: Vec<MonitorRect> = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (position.x, position.y, size.width, size.height)
        })
        .collect();

    let Some(geometry) = geometry else {
        return;
    };
    if !visible_on_a_monitor(&geometry, &monitors) {
        let _ = window.center();
        return;
    }
    let _ = window.set_size(tauri::PhysicalSize::new(geometry.width, geometry.height));
    let _ = window.set_position(tauri::PhysicalPosition::new(geometry.x, geometry.y));
    if geometry.maximized {
        let _ = window.maximize();
    }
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
                        let session_id = SessionId::new();
                        // Size, position and "maximized" come back through `settings.get`, the
                        // same call path the frontend uses (S6-00). The stored value is text, so
                        // Sprint 6-03 only replaces the transport.
                        if let Some(main) = app.get_webview_window("main") {
                            let geometry = tauri::async_runtime::block_on(load_window_state(
                                Arc::clone(&handler),
                                session_id,
                            ));
                            apply_window_state(&main, geometry);
                            let save_handler = Arc::clone(&handler);
                            let close_window = main.clone();
                            main.on_window_event(move |event| {
                                if matches!(event, tauri::WindowEvent::CloseRequested { .. })
                                    && let Some(geometry) = geometry_of(&close_window)
                                {
                                    tauri::async_runtime::block_on(save_window_state(
                                        Arc::clone(&save_handler),
                                        session_id,
                                        &geometry,
                                    ));
                                }
                            });
                        }
                        AppState::ready(handler, session_id)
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

    fn geometry() -> WindowGeometry {
        WindowGeometry {
            x: 120,
            y: 64,
            width: 1440,
            height: 900,
            maximized: false,
        }
    }

    #[test]
    fn a_window_state_round_trips_as_text() {
        let state = geometry();
        assert_eq!(parse_window_state(&window_state_text(&state)), Some(state));

        let maximized = WindowGeometry {
            maximized: true,
            ..geometry()
        };
        assert_eq!(
            parse_window_state(&window_state_text(&maximized)),
            Some(maximized)
        );
    }

    #[test]
    fn damaged_window_states_are_ignored() {
        for text in [
            "",
            "   ",
            "{",
            "null",
            "[]",
            r#"{"x":120,"y":64,"width":1440}"#,
            r#"{"x":120,"y":64,"width":100,"height":900}"#,
            r#"{"x":120,"y":64,"width":1440,"height":100}"#,
            r#"{"x":120,"y":64,"width":99999,"height":900}"#,
            r#"{"x":999999,"y":64,"width":1440,"height":900}"#,
            r#"{"x":"120","y":64,"width":1440,"height":900}"#,
            r#"{"x":120,"y":64,"width":-1440,"height":900}"#,
        ] {
            assert_eq!(parse_window_state(text), None, "{text}");
        }
    }

    #[test]
    fn a_stored_position_must_be_visible_on_a_monitor() {
        let monitors = [(0, 0, 1920, 1080), (1920, 0, 2560, 1440)];

        assert!(visible_on_a_monitor(&geometry(), &monitors));
        assert!(visible_on_a_monitor(
            &WindowGeometry {
                x: 2000,
                y: 100,
                ..geometry()
            },
            &monitors
        ));
        // The monitor of the stored position is gone, so the window must start centered.
        assert!(!visible_on_a_monitor(
            &WindowGeometry {
                x: 5000,
                y: 3000,
                ..geometry()
            },
            &monitors
        ));
        // Only a few pixels peeking in are not enough to be usable.
        assert!(!visible_on_a_monitor(
            &WindowGeometry {
                x: 1900,
                y: -880,
                ..geometry()
            },
            &monitors
        ));
        assert!(!visible_on_a_monitor(&geometry(), &[]));
    }

    #[tokio::test]
    async fn the_window_state_is_stored_and_read_through_the_protocol() {
        let temp = tempfile::tempdir().expect("temp folder");
        let core = Core::start(CoreConfig::new("0.1.0-test", temp.path()))
            .await
            .expect("test core starts");
        let core = Arc::new(core);
        let handler: Arc<dyn Handler> = Arc::new(CoreHandler(Arc::clone(&core)));
        let session_id = SessionId::new();

        assert_eq!(
            load_window_state(Arc::clone(&handler), session_id).await,
            None
        );
        save_window_state(Arc::clone(&handler), session_id, &geometry()).await;
        assert_eq!(
            load_window_state(Arc::clone(&handler), session_id).await,
            Some(geometry())
        );

        // The value lives in the documented text setting.
        let response = handle_request(
            Arc::clone(&handler),
            session_id,
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "settings.get",
                "params": { "keys": ["ui.window_state"] }
            }),
        )
        .await;
        assert_eq!(
            response["result"]["settings"][0]["value"],
            window_state_text(&geometry())
        );

        core.shutdown().await;
        temp.close().expect("temp folder is deleted");
    }
}
