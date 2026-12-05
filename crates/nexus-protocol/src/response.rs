//! Typed responses and the JSON-RPC 2.0 envelope (API.md 2).

use serde::{Deserialize, Serialize};

use crate::error::{NEXUS_ERROR_CODE, NexusError, NexusErrorData};
use crate::methods::system::StatusInfo;
use crate::request::Request;

/// A successful protocol response, tagged by the method it answers.
///
/// Serialized form: `{"method": "system.status", "result": {...}}`. The `method` member makes a
/// response self-describing; JSON-RPC clients may ignore it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "method", content = "result")]
pub enum Response {
    /// `system.status`: server version, uptime, and root status.
    #[serde(rename = "system.status")]
    SystemStatus(StatusInfo),
}

/// The JSON-RPC protocol version carried by every envelope (API.md 2).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub enum JsonRpcVersion {
    /// JSON-RPC 2.0.
    #[default]
    #[serde(rename = "2.0")]
    V2,
}

/// A JSON-RPC request envelope.
///
/// Serialized form: `{"jsonrpc": "2.0", "id": 1, "method": "system.status", "params": {}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RpcRequest {
    /// The JSON-RPC protocol version.
    pub jsonrpc: JsonRpcVersion,
    /// Correlation identifier chosen by the client.
    pub id: u64,
    /// The typed request.
    #[serde(flatten)]
    pub request: Request,
}

/// A successful JSON-RPC response envelope.
///
/// Serialized form: `{"jsonrpc": "2.0", "id": 1, "method": "system.status", "result": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RpcResponse {
    /// The JSON-RPC protocol version.
    pub jsonrpc: JsonRpcVersion,
    /// Correlation identifier copied from the request.
    pub id: u64,
    /// The typed response.
    #[serde(flatten)]
    pub response: Response,
}

/// A JSON-RPC error object (API.md 2 and 4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RpcError {
    /// JSON-RPC error code; NEXUS errors always use [`NEXUS_ERROR_CODE`].
    pub code: i32,
    /// Human-readable message.
    pub message: String,
    /// NEXUS error data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<NexusErrorData>,
}

impl From<NexusError> for RpcError {
    fn from(error: NexusError) -> Self {
        let data = NexusErrorData::from(&error);
        Self {
            code: NEXUS_ERROR_CODE,
            message: error.message,
            data: Some(data),
        }
    }
}

/// A JSON-RPC error response envelope.
///
/// Serialized form: `{"jsonrpc": "2.0", "id": 17, "error": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RpcErrorResponse {
    /// The JSON-RPC protocol version.
    pub jsonrpc: JsonRpcVersion,
    /// Correlation identifier copied from the request.
    pub id: u64,
    /// The error object.
    pub error: RpcError,
}
