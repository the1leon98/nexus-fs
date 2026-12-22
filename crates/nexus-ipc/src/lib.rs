//! Transport for the NEXUS FS protocol.
//!
//! This crate provides the in-process transport used in Sprints 1-5 and the Windows named-pipe
//! server and client used from Sprint 6. It knows the protocol but not the core; the host
//! passes in a handler, a principal resolver for `session.hello`, and an event source.

#![allow(unsafe_code)]
// Unsafe code is allowed only in this crate (Windows API). Every unsafe block needs a // SAFETY: comment.
//  See docs/architecture/ARCHITECTURE.md, section 3.2.
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod framing;
pub mod in_process;
pub mod launcher;
pub mod logging;
pub mod pipe_client;
pub mod pipe_server;
pub mod platform;
pub mod security;
pub mod transport;

pub use in_process::InProcessTransport;
pub use launcher::{connect_or_spawn, connect_or_spawn_at};
pub use logging::{REDACTED, log_request, redact_params, redacted_request_params};
pub use nexus_protocol;
pub use nexus_protocol::{ErrorCode, NexusError, Principal, Request, RequestContext, Response};
pub use pipe_client::PipeClient;
pub use pipe_server::{
    EventSource, PipeServer, PipeServerConfig, PrincipalResolver, ResolverFuture,
};
pub use platform::windows_build;
pub use security::{PipeSecurity, current_user_sid, pipe_name, pipe_name_for_data_dir};
pub use transport::{Handler, ResponseFuture, Transport};

/// Methods that only read data and may therefore be retried once after a reconnect.
///
/// Fixed list: every other method, including unknown methods and `files.open_external`, counts as
/// a write and is never retried automatically (S6-03). Desktop host, CLI and `nexus-mcp` share
/// this rule.
#[must_use]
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
            | "projects.get_context"
            | "search.files"
            | "search.content"
            | "tags.list"
            | "ui.pins.list"
            | "ui.recent.list"
            | "settings.get"
            | "profiles.list"
            | "grants.list"
            | "approvals.list"
            | "audit.list"
    )
}

/// Exit code of `nexusd` when its data folder lies at a redirected location (BUG-014).
pub const DATA_LOCATION_MISMATCH_EXIT_CODE: u8 = 3;

/// Errors of the named-pipe transport and its Windows helpers.
#[derive(Debug, thiserror::Error)]
pub enum PipeError {
    /// A Windows API call failed.
    #[error("Windows API error: {0}")]
    Windows(#[from] windows::core::Error),
    /// A pipe read or write failed.
    #[error("pipe I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The message or data stream violated the pipe protocol.
    #[error("pipe protocol error: {0}")]
    Protocol(String),
    /// The frame length exceeds the 16 MiB message limit.
    #[error("message of {size} bytes exceeds the limit of {limit} bytes")]
    MessageTooLarge {
        /// Declared or actual size.
        size: u64,
        /// Maximum accepted size.
        limit: u64,
    },
    /// The pipe server is not the executable the caller expected.
    #[error("unexpected pipe server: expected {expected}, found {actual}")]
    UnexpectedServer {
        /// Normalized path the caller expected.
        expected: String,
        /// Normalized path of the actual server process.
        actual: String,
    },
    /// The connection was closed before a response arrived.
    #[error("the pipe connection was closed")]
    Closed,
    /// The spawned server refused to start because its data folder is redirected (BUG-014).
    #[error("the NEXUS service refused to use its data folder")]
    DataLocationMismatch,
}

impl PipeError {
    /// Whether binding the pipe failed because another instance already owns the pipe name.
    ///
    /// Windows reports this as `ERROR_ACCESS_DENIED` or `ERROR_PIPE_BUSY` depending on the
    /// creation flags and the existing instance.
    #[must_use]
    pub fn is_pipe_occupied(&self) -> bool {
        let is_code = |code: Option<u32>| matches!(code, Some(5 | 231));
        match self {
            Self::Windows(error) => {
                let raw = error.code().0 as u32;
                is_code(Some(raw & 0xFFFF))
            }
            Self::Io(error) => is_code(
                error
                    .raw_os_error()
                    .and_then(|code| u32::try_from(code).ok()),
            ),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use nexus_protocol::{
        ClientInfo, ErrorCode, NexusError, Principal, Request, RequestContext, Response,
        RootsListParams, SessionId, StatusInfo, SystemStatusParams,
    };

    use super::*;

    #[derive(Default)]
    struct RecordingHandler {
        seen: Mutex<Vec<(Principal, String)>>,
    }

    impl Handler for RecordingHandler {
        fn handle<'a>(
            &'a self,
            context: &'a RequestContext,
            request: Request,
        ) -> ResponseFuture<'a> {
            self.seen
                .lock()
                .unwrap()
                .push((context.principal.clone(), context.client.name.clone()));

            let response = match request {
                Request::SystemStatus(_) => Ok(Response::SystemStatus(StatusInfo {
                    server_version: "mock-server".to_owned(),
                    protocol_version: "1.0".to_owned(),
                    uptime_ms: 1,
                    roots_online: 0,
                    roots_total: 0,
                    index: None,
                    snapshots: None,
                    recovery: None,
                })),
                _ => Err(NexusError::new(ErrorCode::NotFound, "mock-error")),
            };

            Box::pin(std::future::ready(response))
        }
    }

    fn context() -> RequestContext {
        RequestContext::new(
            Principal::UserCli,
            SessionId::new(),
            ClientInfo::new("ipc-test", "0.0.0"),
        )
    }

    #[tokio::test]
    async fn forwards_context_and_returns_handler_response() {
        let handler = Arc::new(RecordingHandler::default());
        let transport = InProcessTransport::new(handler.clone(), context());

        let response = transport
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await;

        match response {
            Ok(Response::SystemStatus(info)) => assert_eq!(info.server_version, "mock-server"),
            other => panic!("wrong response: {other:?}"),
        }
        let seen = handler.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, Principal::UserCli);
        assert_eq!(seen[0].1, "ipc-test");
    }

    #[tokio::test]
    async fn transport_can_be_reused() {
        let handler = Arc::new(RecordingHandler::default());
        let transport = InProcessTransport::new(handler.clone(), context());

        let _ = transport
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await;
        let _ = transport
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await;

        assert_eq!(handler.seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn returns_the_error_of_the_handler() {
        let transport = InProcessTransport::new(Arc::new(RecordingHandler::default()), context());

        let error = transport
            .call(Request::RootsList(RootsListParams {}))
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(error.message, "mock-error");
    }

    #[test]
    fn exposes_bound_context() {
        let handler = Arc::new(RecordingHandler::default());
        let transport = InProcessTransport::new(handler, context());

        assert_eq!(transport.context().client.name, "ipc-test");
    }

    #[test]
    fn it_compiles() {}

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
            "projects.get_context",
            "search.files",
            "search.content",
            "tags.list",
            "ui.pins.list",
            "ui.recent.list",
            "settings.get",
            "profiles.list",
            "grants.list",
            "approvals.list",
            "audit.list",
        ] {
            assert!(crate::is_read_method(method), "{method}");
            assert!(
                nexus_protocol::Request::ALL_METHOD_NAMES.contains(&method),
                "{method} is not a protocol method"
            );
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
            assert!(!crate::is_read_method(method), "{method}");
        }
    }
}
