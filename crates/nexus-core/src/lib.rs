//! The business logic of NEXUS FS.
//!
//! The single entry point is `Core::handle(ctx, Request) -> Response`. Its modules cover
//! dispatching, roots, files, operations, safety, permissions, approvals, audit, projects,
//! tags, settings, AI orchestration, events, and path locks.
//!
//! Sprint 1 runs the core in-process without a database. [`Core::start`] therefore only needs a
//! [`CoreConfig`], and `system.status` reports the configured server version, the protocol
//! version, uptime, and zero roots.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod config;
pub mod context;
mod dispatcher;

pub use config::CoreConfig;
pub use context::{ClientInfo, Principal, RequestContext};
pub use nexus_protocol::{Request, Response, SessionId, StatusInfo, SystemStatusParams};

use std::time::Instant;

use nexus_protocol::{NexusError, protocol_version_string};

/// The NEXUS FS core.
///
/// The core owns the business logic and is shared by desktop, CLI, MCP, and tests. It is created
/// once per process and reached through `handle`.
#[derive(Debug)]
pub struct Core {
    config: CoreConfig,
    started_at: Instant,
}

impl Core {
    /// Creates a core from static configuration.
    ///
    /// The result is fallible because later tasks add database and root startup steps that can
    /// fail. In Sprint 1 startup cannot fail yet.
    pub fn start(config: CoreConfig) -> Result<Self, NexusError> {
        Ok(Self {
            config,
            started_at: Instant::now(),
        })
    }

    /// Handles one protocol request for the given caller context.
    ///
    /// This is the only entry point clients use; it never depends on the transport.
    #[must_use]
    pub fn handle(&self, context: &RequestContext, request: Request) -> Response {
        dispatcher::dispatch(self, context, request)
    }

    /// Builds the `system.status` result.
    #[must_use]
    pub fn status(&self) -> StatusInfo {
        let uptime_ms = u64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        StatusInfo {
            server_version: self.config.server_version.clone(),
            protocol_version: protocol_version_string(),
            uptime_ms,
            roots_online: 0,
            roots_total: 0,
        }
    }

    /// Returns the configuration this core was started with.
    #[must_use]
    pub fn config(&self) -> &CoreConfig {
        &self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_protocol::{ClientInfo, Principal, SessionId, SystemStatusParams};

    fn context(principal: Principal) -> RequestContext {
        RequestContext::new(
            principal,
            SessionId::new(),
            ClientInfo::new("core-test", "0.0.0"),
        )
    }

    #[test]
    fn start_succeeds_with_config() {
        let core = Core::start(CoreConfig::new("0.1.0-test")).unwrap();
        assert_eq!(core.config().server_version, "0.1.0-test");
    }

    #[test]
    fn handle_system_status_reports_version_and_empty_roots() {
        let core = Core::start(CoreConfig::new("0.1.0-test")).unwrap();

        let response = core.handle(
            &context(Principal::UserDesktop),
            Request::SystemStatus(SystemStatusParams {}),
        );

        match response {
            Response::SystemStatus(info) => {
                assert_eq!(info.server_version, "0.1.0-test");
                assert_eq!(info.protocol_version, "1.0");
                assert_eq!(info.roots_online, 0);
                assert_eq!(info.roots_total, 0);
            }
        }
    }

    #[test]
    fn every_principal_may_read_status() {
        let core = Core::start(CoreConfig::default()).unwrap();
        let principals = [
            Principal::UserDesktop,
            Principal::UserCli,
            Principal::Agent("test-agent".to_owned()),
            Principal::AiWorkspace,
        ];

        for principal in principals {
            let response = core.handle(
                &context(principal),
                Request::SystemStatus(SystemStatusParams {}),
            );
            assert!(matches!(response, Response::SystemStatus(_)));
        }
    }

    #[test]
    fn it_compiles() {}
}
