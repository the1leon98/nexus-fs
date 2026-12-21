//! Types for `diagnostics.report` (API.md 5, S8-04).

use serde::{Deserialize, Serialize};

/// Parameters for `diagnostics.report`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticsReportParams {
    /// Existing folder that receives the report folder.
    pub target_dir: String,
    /// Only compute the file list; write nothing.
    #[serde(default)]
    pub dry_run: bool,
}

/// Result of `diagnostics.report`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DiagnosticsReportResult {
    /// Canonical folder that receives the report folder.
    pub directory: String,
    /// Name of the report folder inside `directory`.
    pub folder_name: String,
    /// Files inside `directory`, relative to it and without secrets or file contents.
    pub files: Vec<String>,
    /// Running NEXUS version.
    pub version: String,
    /// Windows version as `major.minor.build`.
    pub windows_build: String,
    /// Whether the folder was written (`false` for a dry run).
    pub written: bool,
}
