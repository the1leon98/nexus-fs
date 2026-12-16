//! Resilient pipe connection for the `nexus` command-line client (S6-03).
//!
//! The client always connects through `nexus_ipc::connect_or_spawn` and sends `session.hello`
//! with `kind = cli`; the principal `user:cli` is derived by `nexusd` (API.md 3). When the daemon
//! shuts down in idle or the pipe closes, a read request is retried once after a reconnect while a
//! write request is never repeated.

use nexus_ipc::{PipeClient, Transport, connect_or_spawn};
use nexus_protocol::{
    ClientHelloDto, ClientKind, ErrorCode, NexusError, Request, Response, SessionHelloParams,
};

/// Error message shown when the service cannot be reached.
pub const SERVICE_UNREACHABLE_MESSAGE: &str = "NEXUS service not reachable";

/// Message `nexus-ipc` uses when the pipe connection was closed before a response arrived.
const CONNECTION_CLOSED_MESSAGE: &str = "The connection to the NEXUS pipe server is closed";

/// Methods that only read data and may therefore be retried once after a reconnect.
///
/// Fixed list: every other method, including unknown methods and `files.open_external`, counts as
/// a write and is never retried automatically.
pub fn is_read_method(method: &str) -> bool {
    matches!(
        method,
        "system.status"
            | "roots.list"
            | "volumes.list"
            | "files.list"
            | "files.get_metadata"
            | "files.read"
            | "ops.history"
            | "ops.get"
            | "projects.list"
            | "search.files"
            | "search.content"
            | "tags.list"
            | "ui.pins.list"
            | "ui.recent.list"
            | "settings.get"
            | "profiles.list"
            | "grants.list"
            | "approvals.list"
    )
}

/// Whether an error means the connection to the server broke.
pub fn is_disconnect(error: &NexusError) -> bool {
    error.code == ErrorCode::ShuttingDown
        || (error.code == ErrorCode::IoError && error.message == CONNECTION_CLOSED_MESSAGE)
}

fn unreachable_error() -> NexusError {
    NexusError::new(ErrorCode::IoError, SERVICE_UNREACHABLE_MESSAGE)
}

fn cli_hello() -> SessionHelloParams {
    SessionHelloParams {
        protocol_version: nexus_protocol::protocol_version_string(),
        client: ClientHelloDto {
            kind: ClientKind::Cli,
            name: "nexus-cli".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            display: None,
        },
        agent_profile: None,
    }
}

/// Pipe connection of the CLI with the reconnection rule from S6-03.
pub struct CliClient {
    hello: SessionHelloParams,
    connection: Option<PipeClient>,
}

impl CliClient {
    /// Creates a client that connects on the first request.
    #[must_use]
    pub fn new() -> Self {
        Self {
            hello: cli_hello(),
            connection: None,
        }
    }

    async fn ensure_connected(&mut self) -> Result<(), NexusError> {
        if self.connection.is_some() {
            return Ok(());
        }
        let pipe = connect_or_spawn().await.map_err(|_| unreachable_error())?;
        match pipe.call(Request::SessionHello(self.hello.clone())).await {
            Ok(Response::SessionHello(_)) => {
                self.connection = Some(pipe);
                Ok(())
            }
            Ok(_) => Err(NexusError::new(
                ErrorCode::Internal,
                "The NEXUS service answered the handshake unexpectedly",
            )),
            Err(error) if is_disconnect(&error) => Err(unreachable_error()),
            Err(error) => Err(error),
        }
    }

    /// Sends one protocol request.
    ///
    /// A read request is retried exactly once after a reconnect when the server answers
    /// `SHUTTING_DOWN` or closes the pipe. A write request is never retried.
    ///
    /// # Errors
    /// Returns the server error, or `IO_ERROR` with [`SERVICE_UNREACHABLE_MESSAGE`] when the
    /// service cannot be reached or the connection broke on a write request.
    pub async fn call(&mut self, request: Request) -> Result<Response, NexusError> {
        let may_retry = is_read_method(request.method_name());
        let mut retried = false;
        loop {
            self.ensure_connected().await?;
            let response = match self.connection.as_ref() {
                Some(pipe) => pipe.call(request.clone()).await,
                None => return Err(unreachable_error()),
            };
            match response {
                Ok(response) => return Ok(response),
                Err(error) if is_disconnect(&error) => {
                    self.connection = None;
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

impl Default for CliClient {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{is_disconnect, is_read_method};
    use nexus_protocol::{ErrorCode, NexusError, Request};

    #[test]
    fn read_methods_follow_the_fixed_list_and_unknown_methods_are_writes() {
        for method in [
            "system.status",
            "roots.list",
            "volumes.list",
            "files.list",
            "files.get_metadata",
            "files.read",
            "ops.history",
            "ops.get",
            "projects.list",
            "search.files",
            "search.content",
            "tags.list",
            "ui.pins.list",
            "ui.recent.list",
            "settings.get",
            "profiles.list",
            "grants.list",
            "approvals.list",
        ] {
            assert!(is_read_method(method), "{method}");
            assert!(Request::ALL_METHOD_NAMES.contains(&method), "{method}");
        }
        for method in [
            "files.create",
            "files.edit",
            "files.rename",
            "files.move",
            "files.copy",
            "files.delete",
            "files.open_external",
            "ops.undo",
            "settings.set",
            "approvals.decide",
            "unknown.method",
            "",
        ] {
            assert!(!is_read_method(method), "{method}");
        }
    }

    #[test]
    fn only_shutting_down_and_a_closed_pipe_count_as_a_disconnect() {
        assert!(is_disconnect(&NexusError::new(
            ErrorCode::ShuttingDown,
            "The NEXUS service is shutting down"
        )));
        assert!(is_disconnect(&NexusError::new(
            ErrorCode::IoError,
            "The connection to the NEXUS pipe server is closed"
        )));
        assert!(!is_disconnect(&NexusError::new(
            ErrorCode::IoError,
            "Windows reported an error"
        )));
        assert!(!is_disconnect(&NexusError::new(
            ErrorCode::NotFound,
            "The entry does not exist"
        )));
    }
}
