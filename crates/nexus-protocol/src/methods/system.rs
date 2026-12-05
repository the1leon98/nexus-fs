//! Types for the `system.status` method (API.md 5).

use serde::{Deserialize, Serialize};

/// Parameters for `system.status`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SystemStatusParams {}

/// Result of `system.status`: version, uptime, and root availability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StatusInfo {
    /// Version of the running NEXUS server.
    pub server_version: String,
    /// Protocol version in `"MAJOR.MINOR"` form.
    pub protocol_version: String,
    /// Server uptime in milliseconds.
    pub uptime_ms: u64,
    /// Number of roots that are currently online.
    pub roots_online: u32,
    /// Total number of configured roots.
    pub roots_total: u32,
}
