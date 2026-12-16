//! Types for the `session.hello` handshake (API.md 3, S6-01).

use serde::{Deserialize, Serialize};

use crate::ids::SessionId;

/// The kind of client that opens a session.
///
/// The server derives the principal from this value; the client cannot send a principal of its
/// own (API.md 3, SECURITY.md 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    /// The desktop application (`user:desktop`).
    Desktop,
    /// The command-line client (`user:cli`).
    Cli,
    /// A model context protocol client (`agent:<profile>`).
    Mcp,
}

/// Display information claimed by the client.
///
/// These values are shown on agent cards and never used for authorization or any other
/// decision (API.md 3).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClientDisplayDto {
    /// Provider claimed by the client, for example `Anthropic`.
    pub provider: String,
    /// Model claimed by the client, for example `Claude`.
    pub model: String,
    /// Locality claimed by the client, for example `cloud` or `local`.
    pub locality: String,
}

/// Client identification sent in `session.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClientHelloDto {
    /// Kind of client software.
    pub kind: ClientKind,
    /// Client name, for example `nexus-mcp`.
    pub name: String,
    /// Client version, for example `0.1.0`.
    pub version: String,
    /// Optional display information for agent cards. Never used for authorization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<ClientDisplayDto>,
}

/// Parameters of the `session.hello` handshake.
///
/// Unknown fields are rejected so that a client cannot smuggle caller-context members into the
/// hello message (SEC-20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionHelloParams {
    /// Protocol version in `MAJOR.MINOR` form, for example `1.0`.
    pub protocol_version: String,
    /// Description of the calling client.
    pub client: ClientHelloDto,
    /// Agent profile identifier, required when `client.kind` is `mcp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_profile: Option<String>,
}

/// Result of a successful `session.hello` handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SessionHelloResult {
    /// Identifier of the new session on this connection.
    pub session_id: SessionId,
    /// Version of the running NEXUS server.
    pub server_version: String,
    /// Protocol version spoken by the server.
    pub protocol_version: String,
    /// Server-determined principal, for example `user:desktop` or `agent:coding-agent`.
    pub principal: String,
    /// Protocol methods and transport capabilities the server accepts.
    pub capabilities: Vec<String>,
}
