//! Typed requests for every protocol method (API.md 2 and 5).

use serde::{Deserialize, Serialize};

use crate::methods::files::{
    FilesGetMetadataParams, FilesListParams, FilesOpenExternalParams, FilesReadParams,
};
use crate::methods::roots::{
    RootsAddParams, RootsListParams, RootsRemoveParams, RootsUpdateParams,
};
use crate::methods::settings::{SettingsGetParams, SettingsSetParams};
use crate::methods::system::SystemStatusParams;
use crate::methods::volumes::VolumesListParams;

/// A protocol request, tagged by its method name.
///
/// Serialized form: `{"method": "system.status", "params": {}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    /// `system.status`: server version, uptime, and root status.
    #[serde(rename = "system.status")]
    SystemStatus(SystemStatusParams),
    /// `roots.list`: storage roots with their availability.
    #[serde(rename = "roots.list")]
    RootsList(RootsListParams),
    /// `roots.add`: use an existing folder as a storage root.
    #[serde(rename = "roots.add")]
    RootsAdd(RootsAddParams),
    /// `roots.update`: rename a storage root in NEXUS.
    #[serde(rename = "roots.update")]
    RootsUpdate(RootsUpdateParams),
    /// `roots.remove`: forget a storage root without touching its files.
    #[serde(rename = "roots.remove")]
    RootsRemove(RootsRemoveParams),
    /// `volumes.list`: available volumes.
    #[serde(rename = "volumes.list")]
    VolumesList(VolumesListParams),
    /// `files.list`: entries of a folder.
    #[serde(rename = "files.list")]
    FilesList(FilesListParams),
    /// `files.get_metadata`: properties of a file or folder.
    #[serde(rename = "files.get_metadata")]
    FilesGetMetadata(FilesGetMetadataParams),
    /// `files.read`: content of a file.
    #[serde(rename = "files.read")]
    FilesRead(FilesReadParams),
    /// `files.open_external`: open a file with its default program.
    #[serde(rename = "files.open_external")]
    FilesOpenExternal(FilesOpenExternalParams),
    /// `settings.get`: read known settings.
    #[serde(rename = "settings.get")]
    SettingsGet(SettingsGetParams),
    /// `settings.set`: change one known setting.
    #[serde(rename = "settings.set")]
    SettingsSet(SettingsSetParams),
}
