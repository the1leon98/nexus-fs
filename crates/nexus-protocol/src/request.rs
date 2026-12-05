//! Typed requests for every protocol method (API.md 2 and 5).

use serde::{Deserialize, Serialize};

use crate::methods::system::SystemStatusParams;

/// A protocol request, tagged by its method name.
///
/// Serialized form: `{"method": "system.status", "params": {}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    /// `system.status`: server version, uptime, and root status.
    #[serde(rename = "system.status")]
    SystemStatus(SystemStatusParams),
}
