//! Types for the `system.status` method (API.md 5).

use serde::{Deserialize, Serialize};

/// Parameters for `system.status`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SystemStatusParams {}

/// Progress of the index across all roots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct IndexStatusInfo {
    /// Whether at least one root is being indexed right now.
    pub scanning: bool,
    /// Folders that the running runs wrote so far, summed over all roots.
    pub folders: u64,
    /// Files that the running runs wrote so far, summed over all roots.
    pub files: u64,
    /// End of the last successful run over all roots, in Unix milliseconds.
    ///
    /// Comes from `scan_runs`, so the status survives a restart. Absent while no run has finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_finished_at: Option<i64>,
}

/// Storage used by snapshots (D-108, S5-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SnapshotStatusInfo {
    /// Number of available snapshots.
    pub count: u64,
    /// Their size in bytes.
    pub used_bytes: u64,
    /// The configured limit in bytes.
    pub limit_bytes: u64,
}

/// Result of `system.status`: version, uptime, root availability, index progress and snapshots.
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
    /// Index progress, if roots are configured. Optional so that the protocol stays 1.x.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<IndexStatusInfo>,
    /// Snapshot usage. Optional so that the protocol stays 1.x.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<SnapshotStatusInfo>,
}
