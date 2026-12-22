//! Resilient pipe connection of `nexus-mcp` to `nexusd` (S6-03, S6-06).
//!
//! The connection always goes through `nexus_ipc::connect_or_spawn`; the server executable check
//! of `PipeClient` stays active and there is no switch to skip it. `session.hello` uses
//! `kind = mcp` with the profile from `--profile`; the principal `agent:<profile>` is derived by
//! `nexusd`. A read request is retried exactly once after a reconnect, a write request never.

use std::fmt;
use std::path::PathBuf;

use nexus_ipc::{PipeClient, PipeError, Transport, connect_or_spawn, is_read_method};
use nexus_protocol::{
    ClientHelloDto, ClientKind, ErrorCode, NexusError, Request, Response, SessionHelloParams,
};
use tokio::sync::Mutex;

/// Message `nexus-ipc` uses when the pipe connection was closed before a response arrived.
const CONNECTION_CLOSED_MESSAGE: &str = "The connection to the NEXUS pipe server is closed";
/// Client name reported in `session.hello` (display only).
const CLIENT_NAME: &str = "nexus-mcp";

/// Guidance shown when the service refuses a redirected data folder (BUG-014).
pub const DATA_FOLDER_GUIDANCE_MESSAGE: &str = "NEXUS FS could not use its data folder from this app. Open NEXUS FS normally once, then restart the agent.";

/// Guidance shown when NEXUS FS was never opened for this data folder (BUG-014).
const NOT_SET_UP_MESSAGE: &str =
    "NEXUS FS has not been set up yet. Open NEXUS FS normally once, then restart the agent.";

/// Returns whether the database of the data folder is certainly missing.
///
/// Without a database there is no agent profile, so starting `nexusd` could only fail. It would
/// also create the data folder, and below `%LOCALAPPDATA%` Windows gives a packaged app a private
/// copy of new folders that hides the real one later.
fn database_is_missing() -> bool {
    let data_dir = nexus_ipc::security::env_data_dir().or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(|value| PathBuf::from(value).join("NEXUS"))
    });
    data_dir.is_some_and(|dir| {
        matches!(
            dir.join("database").join("nexus.db").try_exists(),
            Ok(false)
        )
    })
}

/// A readable connection error shown on stderr before the MCP protocol starts.
#[derive(Debug)]
pub enum StartupError {
    /// The daemon could not be reached or the handshake failed at the transport.
    Connection(String),
    /// The profile is missing, unknown or disabled.
    Profile(String),
    /// The daemon answered the handshake with another protocol error.
    Protocol(NexusError),
}

impl fmt::Display for StartupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connection(message) | Self::Profile(message) => formatter.write_str(message),
            Self::Protocol(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for StartupError {}

fn is_disconnect(error: &NexusError) -> bool {
    error.code == ErrorCode::ShuttingDown
        || (error.code == ErrorCode::IoError && error.message == CONNECTION_CLOSED_MESSAGE)
}

fn hello(profile: &str) -> SessionHelloParams {
    SessionHelloParams {
        protocol_version: nexus_protocol::protocol_version_string(),
        client: ClientHelloDto {
            kind: ClientKind::Mcp,
            name: CLIENT_NAME.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            display: None,
        },
        agent_profile: Some(profile.to_owned()),
    }
}

/// Pipe connection of `nexus-mcp` with the reconnect rule from S6-03.
pub struct McpClient {
    hello: SessionHelloParams,
    profile: String,
    connection: Mutex<Option<PipeClient>>,
}

impl McpClient {
    /// Connects to the daemon (starting it when needed) and performs `session.hello` with
    /// `kind = mcp` and the given profile.
    ///
    /// # Errors
    /// Returns a readable startup error when the daemon cannot be reached, the profile does not
    /// exist or is disabled, or the handshake fails.
    pub async fn connect(profile: &str) -> Result<Self, StartupError> {
        let client = Self {
            hello: hello(profile),
            profile: profile.to_owned(),
            connection: Mutex::new(None),
        };
        match client.open().await {
            Ok(pipe) => {
                *client.connection.lock().await = Some(pipe);
                Ok(client)
            }
            Err(error) if error.code == ErrorCode::PermissionDenied => {
                Err(StartupError::Profile(format!(
                    "agent profile '{}' does not exist or is disabled",
                    client.profile
                )))
            }
            Err(error) if error.code == ErrorCode::IoError => {
                Err(StartupError::Connection(error.message))
            }
            Err(error) => Err(StartupError::Protocol(error)),
        }
    }

    async fn open(&self) -> Result<PipeClient, NexusError> {
        if database_is_missing() {
            return Err(NexusError::new(ErrorCode::IoError, NOT_SET_UP_MESSAGE));
        }
        let pipe = connect_or_spawn().await.map_err(|error| match error {
            PipeError::DataLocationMismatch => {
                NexusError::new(ErrorCode::IoError, DATA_FOLDER_GUIDANCE_MESSAGE)
            }
            error => NexusError::new(
                ErrorCode::IoError,
                format!("could not connect to NEXUS service: {error}"),
            ),
        })?;
        match pipe.call(Request::SessionHello(self.hello.clone())).await {
            Ok(Response::SessionHello(_)) => Ok(pipe),
            Ok(_) => Err(NexusError::new(
                ErrorCode::Internal,
                "The NEXUS service answered the handshake unexpectedly",
            )),
            Err(error) => Err(error),
        }
    }

    /// Sends one protocol request.
    ///
    /// A read request (see [`is_read_method`]) is retried exactly once after reconnecting when the
    /// server answers `SHUTTING_DOWN` or closes the pipe. A write request is never retried.
    ///
    /// # Errors
    /// Returns the server error, or `IO_ERROR` when the connection broke and the request may not
    /// be retried or the reconnect failed.
    pub async fn call(&self, request: Request) -> Result<Response, NexusError> {
        let may_retry = is_read_method(request.method_name());
        let mut retried = false;
        let mut guard = self.connection.lock().await;
        loop {
            if guard.is_none() {
                *guard = Some(self.open().await?);
            }
            let response = match guard.as_ref() {
                Some(pipe) => pipe.call(request.clone()).await,
                None => {
                    return Err(NexusError::new(
                        ErrorCode::IoError,
                        "could not connect to NEXUS service",
                    ));
                }
            };
            match response {
                Ok(response) => return Ok(response),
                Err(error) if is_disconnect(&error) => {
                    *guard = None;
                    if may_retry && !retried {
                        retried = true;
                        continue;
                    }
                    return Err(NexusError::new(
                        ErrorCode::IoError,
                        "could not connect to NEXUS service",
                    ));
                }
                Err(error) => return Err(error),
            }
        }
    }
}

impl fmt::Debug for McpClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("McpClient")
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}
