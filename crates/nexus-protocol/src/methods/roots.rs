//! Types for the `roots.*` methods (API.md 5).

use serde::{Deserialize, Serialize};

use crate::ids::RootId;
use crate::methods::volumes::FsType;

/// Who owns the folder structure of a storage root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootKind {
    /// An existing folder of the user.
    Native,
    /// A folder created by NEXUS.
    Managed,
}

/// Availability of a storage root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootStatus {
    /// The folder can be used.
    Online,
    /// The volume is not available, for example because a drive was unplugged.
    Offline,
    /// The volume is available, but the folder is missing or cannot be opened.
    Error,
    /// A scan is running.
    Scanning,
}

/// A storage root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RootDto {
    /// Identifier of the root.
    pub root_id: RootId,
    /// Native or managed.
    pub kind: RootKind,
    /// Name shown to the user.
    pub display_name: String,
    /// Absolute path of the folder. For an offline root, the last known path.
    pub path: String,
    /// Label of the volume, or `null` if it has none.
    pub volume_label: Option<String>,
    /// File system of the volume.
    pub fs_type: FsType,
    /// Availability.
    pub status: RootStatus,
    /// Free space of the volume in bytes, or `null` if it is offline.
    pub free_bytes: Option<u64>,
    /// Size of the volume in bytes, or `null` if it is offline.
    pub total_bytes: Option<u64>,
    /// Whether file contents of this root may be sent to cloud AI providers (SECURITY.md 8).
    pub ai_cloud_allowed: bool,
    /// Time when the root was added, in Unix milliseconds.
    pub created_at: i64,
}

/// Parameters for `roots.list`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct RootsListParams {}

/// Result of `roots.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RootsListResult {
    /// Roots the caller may read, in the order in which they were added.
    pub roots: Vec<RootDto>,
}

/// Parameters for `roots.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootsAddParams {
    /// Absolute path of an existing folder.
    pub path: String,
    /// Name shown to the user, 1 to 100 characters. Defaults to the name of the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

/// Parameters for `roots.create_managed` (D-105, S5-08).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootsCreateManagedParams {
    /// Folder to create or adopt. Defaults to `%USERPROFILE%\NEXUS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Name shown to the user, 1 to 100 characters. Defaults to the name of the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

/// Parameters for `roots.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootsUpdateParams {
    /// The root to change.
    pub root_id: RootId,
    /// Name, 1 to 100 characters. It stays unchanged when only other fields are changed.
    pub display_name: String,
    /// New value of the cloud-content switch. Only `user:desktop` may change it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_cloud_allowed: Option<bool>,
}

/// Parameters for `roots.remove`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootsRemoveParams {
    /// The root to remove from NEXUS. Its files are not touched.
    pub root_id: RootId,
}

/// Result of `roots.remove`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RootsRemoveResult {
    /// The root that was removed.
    pub root_id: RootId,
}
