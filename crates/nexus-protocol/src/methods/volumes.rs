//! Types for the `volumes.*` methods (API.md 5).

use serde::{Deserialize, Serialize};

/// File system of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum FsType {
    /// NTFS.
    #[serde(rename = "NTFS")]
    Ntfs,
    /// ReFS.
    #[serde(rename = "ReFS")]
    Refs,
    /// exFAT.
    #[serde(rename = "exFAT")]
    ExFat,
    /// FAT32.
    #[serde(rename = "FAT32")]
    Fat32,
    /// Any other file system.
    #[serde(rename = "other")]
    Other,
}

/// Parameters for `volumes.list`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct VolumesListParams {}

/// Result of `volumes.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VolumesListResult {
    /// Volumes that are available and mounted at a drive letter or folder.
    pub volumes: Vec<VolumeDto>,
}

/// A volume that is currently available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VolumeDto {
    /// Volume GUID path. It stays the same when the drive letter changes.
    pub volume_id: String,
    /// Label, or `null` if the volume has none.
    pub label: Option<String>,
    /// File system.
    pub fs_type: FsType,
    /// Drive letters and folders where the volume is mounted, for example `D:\`.
    pub mount_points: Vec<String>,
    /// Whether Windows reports a removable medium.
    pub is_removable: bool,
    /// Size in bytes.
    pub total_bytes: u64,
    /// Free space in bytes.
    pub free_bytes: u64,
}
