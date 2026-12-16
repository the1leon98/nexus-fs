//! Caller context shared by the core and every transport.
//!
//! The context is set by the transport (or host) and never parsed from client JSON. It records
//! who is calling, which session the call belongs to, and which client software is connected.
//! `Principal` values match the names in API.md 3.
//!
//! These types are deliberately not part of [`crate::Request`] or [`crate::RpcRequest`] and
//! implement no `serde` traits: only the transport/host constructs them. A client cannot claim a
//! principal.
//!
//! These types live in the protocol crate so that `nexus-ipc` can pass a context to its handler
//! without depending on `nexus-core` (ARCHITECTURE.md 3.1).

use crate::ids::SessionId;
use crate::methods::session::ClientDisplayDto;

/// The identity on whose behalf a request runs.
///
/// The transport or host resolves the principal; a client cannot claim a different one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Principal {
    /// The desktop application (`user:desktop`).
    UserDesktop,
    /// The command-line client (`user:cli`).
    UserCli,
    /// An external agent identified by its profile name (`agent:<profile>`).
    Agent(String),
    /// The built-in AI workspace (`ai:workspace`).
    AiWorkspace,
}

impl Principal {
    /// Whether a human is calling, through the desktop application or the command line.
    #[must_use]
    pub const fn is_user(&self) -> bool {
        matches!(self, Self::UserDesktop | Self::UserCli)
    }

    /// Returns the stable wire/log name, e.g. `user:desktop` or `agent:coding`.
    #[must_use]
    pub fn as_wire_name(&self) -> String {
        match self {
            Self::UserDesktop => "user:desktop".to_owned(),
            Self::UserCli => "user:cli".to_owned(),
            Self::Agent(profile) => format!("agent:{profile}"),
            Self::AiWorkspace => "ai:workspace".to_owned(),
        }
    }
}

impl core::fmt::Display for Principal {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.as_wire_name())
    }
}

/// Descriptive information about the connected client software.
///
/// Both fields are supplied by the client and are only used for display; they never influence
/// authorization.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ClientInfo {
    /// Client name, e.g. `nexus-mcp`.
    pub name: String,
    /// Client version, e.g. `0.1.0`.
    pub version: String,
    /// Optional display information claimed by the client in `session.hello`.
    pub display: Option<ClientDisplayDto>,
}

impl ClientInfo {
    /// Creates client information from a name and a version.
    #[must_use]
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            display: None,
        }
    }

    /// Adds the client-claimed display information from `session.hello`.
    #[must_use]
    pub fn with_display(mut self, display: Option<ClientDisplayDto>) -> Self {
        self.display = display;
        self
    }
}

/// Per-call context supplied by the transport.
///
/// This value is never deserialized from a client message. It carries the resolved principal,
/// the session identifier, and display information about the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestContext {
    /// Who is calling.
    pub principal: Principal,
    /// Session this call belongs to.
    pub session_id: SessionId,
    /// Display information about the client software.
    pub client: ClientInfo,
}

impl RequestContext {
    /// Creates a request context.
    #[must_use]
    pub fn new(principal: Principal, session_id: SessionId, client: ClientInfo) -> Self {
        Self {
            principal,
            session_id,
            client,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Principal;

    #[test]
    fn principal_wire_names_are_stable() {
        let cases = [
            (Principal::UserDesktop, "user:desktop"),
            (Principal::UserCli, "user:cli"),
            (Principal::Agent("coding".to_owned()), "agent:coding"),
            (Principal::AiWorkspace, "ai:workspace"),
        ];

        for (principal, expected) in cases {
            assert_eq!(principal.as_wire_name(), expected, "{principal:?}");
            assert_eq!(principal.to_string(), expected, "{principal:?}");
            assert_eq!(principal.is_user(), expected.starts_with("user:"));
        }
    }
}
