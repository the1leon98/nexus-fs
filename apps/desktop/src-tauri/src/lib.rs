//! Tauri host for the NEXUS FS desktop application.
//!
//! The host connects to the NEXUS service (`nexusd`) through the named pipe (S6-03). The only
//! frontend-facing protocol command is `nexus_call`, which accepts the JSON-RPC envelope from
//! API.md 2, deserializes the inner [`Request`], and forwards it through the shared
//! [`HostClient`]. The server derives the principal from `session.hello` with `client.kind =
//! desktop`; no request field can change it (API.md 3).
//!
//! When the connection breaks (the daemon shuts down in idle or closes the pipe) a read request is
//! retried exactly once after reconnecting. Write requests are never retried automatically.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexus_ipc::{PipeClient, Transport, connect_or_spawn, connect_or_spawn_at, is_read_method};
use nexus_protocol::{
    ClientHelloDto, ClientKind, ErrorCode, Event, JsonRpcVersion, NexusError, Request, Response,
    RpcError, RpcErrorResponse, RpcId, RpcRequest, RpcResponse, SessionHelloParams,
};
use serde_json::{Value, json};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::{Mutex, broadcast};
use tokio::task::JoinHandle;

/// Client name reported in `session.hello` (display only).
const CLIENT_NAME: &str = "nexus-desktop";

/// Tauri event through which the host forwards events from `events.subscribe`.
const EVENT_CHANNEL: &str = "nexus://event";

/// Error message the frontend shows when the service cannot be reached.
pub const SERVICE_UNREACHABLE_MESSAGE: &str = "NEXUS service not reachable";

/// Message `nexus-ipc` uses when the pipe connection was closed before a response arrived.
const CONNECTION_CLOSED_MESSAGE: &str = "The connection to the NEXUS pipe server is closed";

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

fn unreachable_error() -> NexusError {
    NexusError::new(ErrorCode::IoError, SERVICE_UNREACHABLE_MESSAGE)
}

fn is_disconnect(error: &NexusError) -> bool {
    error.code == ErrorCode::ShuttingDown
        || (error.code == ErrorCode::IoError && error.message == CONNECTION_CLOSED_MESSAGE)
}

fn desktop_hello() -> SessionHelloParams {
    SessionHelloParams {
        protocol_version: nexus_protocol::protocol_version_string(),
        client: ClientHelloDto {
            kind: ClientKind::Desktop,
            name: CLIENT_NAME.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            display: None,
        },
        agent_profile: None,
    }
}

struct Connection {
    client: Arc<PipeClient>,
    event_task: JoinHandle<()>,
}

/// Resilient client for the NEXUS service used by the desktop host.
///
/// The principal is always derived by `nexusd` from the `session.hello` with `kind = desktop`.
/// The connection is started on demand through `connect_or_spawn` (or `connect_or_spawn_at` in
/// tests) and re-established after an idle shutdown or a closed pipe.
pub struct HostClient {
    hello: SessionHelloParams,
    server: Option<PathBuf>,
    connection: Mutex<Option<Connection>>,
    events: broadcast::Sender<Event>,
}

impl HostClient {
    /// Connects to the NEXUS service, starting `nexusd` next to this executable when needed.
    ///
    /// # Errors
    /// Returns `IO_ERROR` with [`SERVICE_UNREACHABLE_MESSAGE`] when the service cannot be reached.
    pub async fn connect() -> Result<Self, NexusError> {
        Self::connect_with(None).await
    }

    /// Connects to the service using an explicit server executable.
    ///
    /// Tests pass the built `nexusd.exe`; the server executable check of [`PipeClient`] remains
    /// active.
    ///
    /// # Errors
    /// Same as [`HostClient::connect`].
    pub async fn connect_at(server_executable: &Path) -> Result<Self, NexusError> {
        Self::connect_with(Some(server_executable.to_path_buf())).await
    }

    async fn connect_with(server: Option<PathBuf>) -> Result<Self, NexusError> {
        let (events, _) = broadcast::channel(256);
        let client = Self {
            hello: desktop_hello(),
            server,
            connection: Mutex::new(None),
            events,
        };
        let _ = client.ensure_connection().await?;
        Ok(client)
    }

    /// Returns a subscription to server events. It survives a reconnect.
    #[must_use]
    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    async fn open_connection(&self) -> Result<Connection, NexusError> {
        let pipe = match &self.server {
            Some(server) => connect_or_spawn_at(server).await,
            None => connect_or_spawn().await,
        }
        .map_err(|_| unreachable_error())?;
        let client = Arc::new(pipe);

        match client.call(Request::SessionHello(self.hello.clone())).await {
            Ok(Response::SessionHello(_)) => {}
            Ok(_) => {
                return Err(NexusError::new(
                    ErrorCode::Internal,
                    "The NEXUS service answered the handshake unexpectedly",
                ));
            }
            Err(error) if is_disconnect(&error) => return Err(unreachable_error()),
            Err(error) => return Err(error),
        }

        let mut events = client.events();
        if let Err(error) = client.subscribe_events().await {
            if is_disconnect(&error) {
                return Err(unreachable_error());
            }
            return Err(error);
        }
        let sender = self.events.clone();
        let event_task = tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(event) => {
                        if sender.send(event).is_err() {
                            // The host has stopped listening; keep the connection alive for calls.
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        Ok(Connection { client, event_task })
    }

    async fn ensure_connection(&self) -> Result<Arc<PipeClient>, NexusError> {
        let mut guard = self.connection.lock().await;
        if let Some(connection) = guard.as_ref() {
            return Ok(Arc::clone(&connection.client));
        }
        let connection = self.open_connection().await?;
        let client = Arc::clone(&connection.client);
        *guard = Some(connection);
        Ok(client)
    }

    async fn invalidate(&self, used: &Arc<PipeClient>) {
        let mut guard = self.connection.lock().await;
        let matches = guard
            .as_ref()
            .is_some_and(|connection| Arc::ptr_eq(&connection.client, used));
        if matches && let Some(connection) = guard.take() {
            connection.event_task.abort();
        }
    }

    /// Sends one protocol request to the service.
    ///
    /// A read request (see [`is_read_method`]) is retried exactly once after a reconnect when the
    /// server answers `SHUTTING_DOWN` or the pipe closes. A write request is never retried.
    ///
    /// # Errors
    /// Returns the protocol error of the server, or `IO_ERROR` with
    /// [`SERVICE_UNREACHABLE_MESSAGE`] when the connection broke and the request may not be
    /// retried or the reconnect failed.
    pub async fn call(&self, request: Request) -> Result<Response, NexusError> {
        let may_retry = is_read_method(request.method_name());
        let mut retried = false;
        loop {
            let client = self.ensure_connection().await?;
            match client.call(request.clone()).await {
                Ok(response) => return Ok(response),
                Err(error) if is_disconnect(&error) => {
                    self.invalidate(&client).await;
                    if may_retry && !retried {
                        retried = true;
                        continue;
                    }
                    return Err(unreachable_error());
                }
                Err(error) => return Err(error),
            }
        }
    }
}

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
/// When the service cannot be reached at startup, the host stays alive and stores the reason
/// instead of aborting. The frontend then shows the message and every `nexus_call` fails with
/// `INTERNAL` (S2-08, S6-03).
pub struct AppState {
    client: Option<Arc<HostClient>>,
    startup_error: Option<String>,
}

impl AppState {
    fn ready(client: Arc<HostClient>) -> Self {
        Self {
            client: Some(client),
            startup_error: None,
        }
    }

    fn failed(message: impl Into<String>) -> Self {
        Self {
            client: None,
            startup_error: Some(message.into()),
        }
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

/// Handles one `nexus_call` value through the pipe client.
///
/// Kept separate from the Tauri wrapper so the protocol path can be tested without a running
/// application.
#[doc(hidden)]
pub async fn handle_request(client: Arc<HostClient>, request: Value) -> Value {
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

    match client.call(rpc_request.request).await {
        Ok(response) => serialize_result(rpc_request.id, response),
        Err(error) => error_response(Some(rpc_request.id), error),
    }
}

/// Routes one request to the service, or answers with the stored startup error.
async fn handle_app_request(state: &AppState, request: Value) -> Value {
    match &state.client {
        Some(client) => handle_request(Arc::clone(client), request).await,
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

/// The frontend-facing command: forward one protocol request to the NEXUS service.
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

/// Reads the window state through the same protocol call the frontend uses (S6-00, S6-03).
async fn load_window_state(client: Arc<HostClient>) -> Option<WindowGeometry> {
    let request = json!({
        "jsonrpc": "2.0",
        "id": "window-state-get",
        "method": "settings.get",
        "params": { "keys": [WINDOW_STATE_KEY] },
    });
    let response = handle_request(client, request).await;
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
async fn save_window_state(client: Arc<HostClient>, geometry: &WindowGeometry) {
    let request = json!({
        "jsonrpc": "2.0",
        "id": "window-state-set",
        "method": "settings.set",
        "params": { "key": WINDOW_STATE_KEY, "value": window_state_text(geometry) },
    });
    let response = handle_request(client, request).await;
    if response.get("error").is_some() {
        eprintln!("nexus: the window state could not be stored");
    }
}

/// Builds the saved geometry from the outer position and the inner (client) size.
///
/// `set_size` sets the inner size, so saved and restored values use the same measure (BUG-011).
fn geometry_from_measurements(
    position: tauri::PhysicalPosition<i32>,
    inner_size: tauri::PhysicalSize<u32>,
    maximized: bool,
) -> WindowGeometry {
    WindowGeometry {
        x: position.x,
        y: position.y,
        width: inner_size.width,
        height: inner_size.height,
        maximized,
    }
}

/// Keeps the last saved normal size and position when the window is closed maximized (BUG-013).
///
/// Only the `maximized` flag changes then; the live measurements of a maximized window are the
/// screen rectangle and must not replace the normal geometry that "Restore" returns to.
fn geometry_to_save(live: WindowGeometry, previous: Option<WindowGeometry>) -> WindowGeometry {
    match (live.maximized, previous) {
        (true, Some(previous)) => WindowGeometry {
            maximized: true,
            ..previous
        },
        _ => live,
    }
}

/// Reads the geometry of a live window, without trusting a maximized window to be restorable.
fn geometry_of(window: &tauri::WebviewWindow) -> Option<WindowGeometry> {
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    let maximized = window.is_maximized().unwrap_or(false);
    Some(geometry_from_measurements(position, size, maximized))
}

/// The window size that `apply_window_state` sets for a stored geometry.
fn restored_size(geometry: &WindowGeometry) -> tauri::PhysicalSize<u32> {
    tauri::PhysicalSize::new(geometry.width, geometry.height)
}

/// Shrinks and moves a visible window rectangle so that it lies inside the work area.
fn fit_to_work_area(window: MonitorRect, area: MonitorRect) -> MonitorRect {
    let (x, y, width, height) = window;
    let (area_x, area_y, area_width, area_height) = area;
    let width = width.min(area_width);
    let height = height.min(area_height);
    let free_x = i32::try_from(area_width - width).unwrap_or(i32::MAX);
    let free_y = i32::try_from(area_height - height).unwrap_or(i32::MAX);
    (
        x.clamp(area_x, area_x.saturating_add(free_x)),
        y.clamp(area_y, area_y.saturating_add(free_y)),
        width,
        height,
    )
}

/// Keeps the window above the taskbar of its monitor.
///
/// A window that the user placed partly outside the screen stays there with `only_oversized`;
/// it changes only when it is larger than the work area.
fn keep_in_work_area(window: &tauri::WebviewWindow, only_oversized: bool) {
    let (Ok(Some(monitor)), Ok(position), Ok(inner), Ok(outer)) = (
        window.current_monitor(),
        window.outer_position(),
        window.inner_size(),
        window.outer_size(),
    ) else {
        return;
    };
    let area = monitor.work_area();
    let area = (
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
    );
    if only_oversized && inner.width <= area.2 && inner.height <= area.3 {
        return;
    }
    // Windows adds an invisible resize border on the left and right of the visible window.
    let border = i32::try_from(outer.width.saturating_sub(inner.width) / 2).unwrap_or(0);
    let visible = (position.x + border, position.y, inner.width, inner.height);
    let fitted = fit_to_work_area(visible, area);
    if fitted == visible {
        return;
    }
    let _ = window.set_size(tauri::PhysicalSize::new(fitted.2, fitted.3));
    let _ = window.set_position(tauri::PhysicalPosition::new(fitted.0 - border, fitted.1));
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
        keep_in_work_area(window, false);
        return;
    };
    if !visible_on_a_monitor(&geometry, &monitors) {
        let _ = window.center();
        keep_in_work_area(window, false);
        return;
    }
    let _ = window.set_size(restored_size(&geometry));
    let _ = window.set_position(tauri::PhysicalPosition::new(geometry.x, geometry.y));
    keep_in_work_area(window, true);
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

/// One of the personal folders that Windows creates for every user.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PersonalFolder {
    kind: &'static str,
    path: String,
}

/// Keeps the folders that exist; each path appears once.
fn existing_folders(
    candidates: impl IntoIterator<Item = (&'static str, Option<std::path::PathBuf>)>,
) -> Vec<PersonalFolder> {
    let mut folders: Vec<PersonalFolder> = Vec::new();
    for (kind, path) in candidates {
        let Some(path) = path.filter(|path| path.is_dir()) else {
            continue;
        };
        let path = path.to_string_lossy().into_owned();
        if !folders
            .iter()
            .any(|folder| folder.path.eq_ignore_ascii_case(&path))
        {
            folders.push(PersonalFolder { kind, path });
        }
    }
    folders
}

/// Lists Desktop, Documents and the other personal folders where Windows really keeps them, also
/// when they were moved, for example to OneDrive, together with the drive Windows runs from.
/// Nothing is added; the user chooses first.
#[tauri::command]
fn windows_folders(app: tauri::AppHandle) -> Value {
    let path = app.path();
    let folders: Vec<Value> = existing_folders([
        ("desktop", path.desktop_dir().ok()),
        ("documents", path.document_dir().ok()),
        ("downloads", path.download_dir().ok()),
        ("pictures", path.picture_dir().ok()),
        ("music", path.audio_dir().ok()),
        ("videos", path.video_dir().ok()),
    ])
    .into_iter()
    .map(|folder| json!({ "kind": folder.kind, "path": folder.path }))
    .collect();
    json!({ "folders": folders, "system_drive": std::env::var("SystemDrive").ok() })
}

/// Reports why the service could not be reached at startup, or `None` when it is running.
#[tauri::command]
fn startup_error(state: State<'_, AppState>) -> Option<String> {
    state.startup_error.clone()
}

/// Whether the main window may show this address: only the bundled app (and the dev server).
fn is_app_url(url: &tauri::Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("http" | "https", Some("tauri.localhost")) | ("tauri", Some("localhost")) => true,
        ("http", Some("localhost")) => cfg!(debug_assertions) && url.port() == Some(1420),
        _ => false,
    }
}

/// Blocks every navigation away from the app, for example by a dropped link (BUG-017).
fn navigation_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|_, url| is_app_url(url))
        .build()
}

/// Starts the desktop application.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(navigation_guard())
        .setup(|app| {
            let state = match tauri::async_runtime::block_on(HostClient::connect()) {
                Ok(client) => {
                    let client = Arc::new(client);
                    let mut events = client.events();
                    let window = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        loop {
                            match events.recv().await {
                                Ok(event) => {
                                    let _ = window.emit(EVENT_CHANNEL, event);
                                }
                                // A slow frontend may miss events, but must keep receiving.
                                Err(broadcast::error::RecvError::Lagged(_)) => {}
                                Err(broadcast::error::RecvError::Closed) => break,
                            }
                        }
                    });
                    // Size, position and "maximized" come back through `settings.get`, the
                    // same call path the frontend uses (S6-00, S6-03).
                    if let Some(main) = app.get_webview_window("main") {
                        let geometry = tauri::async_runtime::block_on(load_window_state(
                            Arc::clone(&client),
                        ));
                        apply_window_state(&main, geometry);
                        let save_client = Arc::clone(&client);
                        let close_window = main.clone();
                        main.on_window_event(move |event| {
                            if matches!(event, tauri::WindowEvent::CloseRequested { .. })
                                && let Some(live) = geometry_of(&close_window)
                            {
                                let saved = geometry_to_save(live, geometry);
                                tauri::async_runtime::block_on(save_window_state(
                                    Arc::clone(&save_client),
                                    &saved,
                                ));
                            }
                        });
                    }
                    AppState::ready(client)
                }
                Err(_) => AppState::failed(format!(
                    "{SERVICE_UNREACHABLE_MESSAGE}. Choose a writable data folder or set NEXUS_DATA_DIR."
                )),
            };
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            nexus_call,
            pick_folder,
            windows_folders,
            startup_error
        ])
        .run(tauri::generate_context!())
        .expect("error while running the NEXUS FS desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_request(id: u64) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "system.status",
            "params": {}
        })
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
    fn saved_and_restored_window_size_use_the_inner_size() {
        let position = tauri::PhysicalPosition::new(120, 64);
        let inner_size = tauri::PhysicalSize::new(1440, 900);
        let saved = geometry_from_measurements(position, inner_size, false);
        let restored = parse_window_state(&window_state_text(&saved)).expect("stored state");

        assert_eq!((restored.width, restored.height), (1440, 900));
        assert_eq!(
            (
                restored_size(&restored).width,
                restored_size(&restored).height
            ),
            (1440, 900)
        );
        assert_eq!((saved.x, saved.y), (120, 64));

        let maximized = geometry_from_measurements(position, inner_size, true);
        let restored_maximized =
            parse_window_state(&window_state_text(&maximized)).expect("stored maximized state");
        assert!(restored_maximized.maximized);
        assert_eq!(
            (
                restored_maximized.width,
                restored_maximized.height,
                restored_size(&restored_maximized).width,
                restored_size(&restored_maximized).height
            ),
            (1440, 900, 1440, 900)
        );
        // Older values with the same JSON shape stay readable without a migration.
        assert_eq!(
            parse_window_state(r#"{"x":120,"y":64,"width":1456,"height":909,"maximized":false}"#),
            Some(WindowGeometry {
                x: 120,
                y: 64,
                width: 1456,
                height: 909,
                maximized: false,
            })
        );
    }

    #[test]
    fn personal_folders_must_exist_and_appear_once() {
        let temp = tempfile::tempdir().expect("temp folder");
        let real = temp.path().join("Desktop");
        std::fs::create_dir(&real).expect("folder");
        let folders = existing_folders([
            ("desktop", Some(real.clone())),
            ("documents", Some(temp.path().join("missing"))),
            ("music", None),
            ("pictures", Some(real.clone())),
        ]);
        assert_eq!(
            folders,
            [PersonalFolder {
                kind: "desktop",
                path: real.to_string_lossy().into_owned(),
            }]
        );
        temp.close().expect("temp folder is deleted");
    }

    #[test]
    fn the_window_only_shows_the_app() {
        let allowed = |url: &str| is_app_url(&url.parse().expect("test url"));
        assert!(allowed("http://tauri.localhost/"));
        assert!(allowed("tauri://localhost/index.html"));
        for url in [
            "https://example.com/",
            "https://tauri.localhost.example.com/",
            "http://localhost:8080/",
            "file:///C:/Windows/win.ini",
            "about:blank",
            "data:text/html,x",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }

    #[test]
    fn the_window_fits_above_the_taskbar() {
        // Full HD with 125 % scaling: 1440 x 900 becomes 1800 x 1125 physical pixels.
        let full_hd = (0, 0, 1920, 1020);
        assert_eq!(
            fit_to_work_area((60, 60, 1800, 1125), full_hd),
            (60, 0, 1800, 1020)
        );
        // A window that fits stays where it is, also exactly at the edges.
        assert_eq!(
            fit_to_work_area((60, 60, 1440, 900), full_hd),
            (60, 60, 1440, 900)
        );
        assert_eq!(fit_to_work_area(full_hd, full_hd), full_hd);
        // Second monitor on the left, taskbar at the top.
        assert_eq!(
            fit_to_work_area((-1300, 0, 1440, 900), (-1280, 48, 1280, 976)),
            (-1280, 48, 1280, 900)
        );
    }

    #[test]
    fn closing_maximized_keeps_the_last_saved_normal_geometry() {
        let normal = WindowGeometry {
            x: 120,
            y: 64,
            width: 1360,
            height: 820,
            maximized: false,
        };
        let live_maximized = WindowGeometry {
            x: -8,
            y: -8,
            width: 1936,
            height: 1161,
            maximized: true,
        };

        let saved = geometry_to_save(live_maximized, Some(normal));
        assert_eq!(
            saved,
            WindowGeometry {
                maximized: true,
                ..normal
            }
        );
        // Closing maximized again after a restart keeps the same normal geometry.
        assert_eq!(geometry_to_save(live_maximized, Some(saved)), saved);

        let moved = WindowGeometry {
            x: 200,
            y: 100,
            width: 1440,
            height: 900,
            maximized: false,
        };
        assert_eq!(geometry_to_save(moved, Some(saved)), moved);
        // Without a stored state there is no earlier normal geometry to keep.
        assert_eq!(geometry_to_save(live_maximized, None), live_maximized);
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
}
