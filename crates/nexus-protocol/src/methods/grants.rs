//! Types for `grants.*`: permissions of agent principals per storage root (API.md 5, S6-04).

use serde::{Deserialize, Serialize};

use crate::ids::RootId;

/// A grantable permission of an agent (DATABASE.md 6.13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum PermissionDto {
    /// List folders and read files.
    #[serde(rename = "filesystem.read")]
    FilesystemRead,
    /// Search the index of the root.
    #[serde(rename = "filesystem.search")]
    FilesystemSearch,
    /// Create files and folders.
    #[serde(rename = "filesystem.create")]
    FilesystemCreate,
    /// Change file content.
    #[serde(rename = "filesystem.modify")]
    FilesystemModify,
    /// Rename and move entries.
    #[serde(rename = "filesystem.move")]
    FilesystemMove,
    /// Delete entries. Not grantable to agents in v0.1 (D-107).
    #[serde(rename = "filesystem.delete")]
    FilesystemDelete,
}

/// How a permission is applied to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrantModeDto {
    /// The agent may do it directly.
    Allow,
    /// A human must approve before the action runs.
    ApprovalRequired,
}

/// One permission grant of an agent profile on a root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GrantDto {
    /// Profile whose principal is `agent:<profile_id>`.
    pub profile_id: String,
    /// Storage root the grant applies to.
    pub root_id: RootId,
    /// The granted permission.
    pub permission: PermissionDto,
    /// Direct use or with human approval.
    pub mode: GrantModeDto,
}

/// Parameters for `grants.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantsListParams {
    /// Only grants of this profile. Omitted lists all grants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
}

/// Result of `grants.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GrantsListResult {
    /// Grants ordered by profile, root and permission.
    pub grants: Vec<GrantDto>,
}

/// Parameters for `grants.set`.
///
/// Either `assign_root = true` assigns the standard rights for the root (SECURITY.md 3), or
/// `permission` changes or removes a single right (`mode = null` removes it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantsSetParams {
    /// Profile whose principal is `agent:<profile_id>`.
    pub profile_id: String,
    /// Storage root the change applies to.
    pub root_id: RootId,
    /// Assign the standard rights (read/search `allow`, create/modify/move `approval_required`).
    #[serde(default)]
    pub assign_root: bool,
    /// Single permission to change or remove; omitted with `assign_root`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<PermissionDto>,
    /// New mode, or `null` to remove the single permission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<GrantModeDto>,
}

/// Result of `grants.set`: all grants of the profile on the root after the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GrantsSetResult {
    /// Grants of the profile on the root, ordered by permission.
    pub grants: Vec<GrantDto>,
}
