//! Typed requests for every protocol method (API.md 2 and 5).

use serde::{Deserialize, Serialize};

use crate::methods::files::{
    FilesCopyParams, FilesCreateParams, FilesDeleteParams, FilesEditParams, FilesGetMetadataParams,
    FilesListParams, FilesMoveParams, FilesOpenExternalParams, FilesReadParams, FilesRenameParams,
};
use crate::methods::ops::{OpsGetParams, OpsHistoryParams, OpsUndoParams};
use crate::methods::projects::{
    ProjectsAddFilesParams, ProjectsCreateParams, ProjectsListParams, ProjectsRemoveFilesParams,
    ProjectsUpdateParams,
};
use crate::methods::roots::{
    RootsAddParams, RootsCreateManagedParams, RootsListParams, RootsRemoveParams, RootsUpdateParams,
};
use crate::methods::search::{SearchContentParams, SearchFilesParams};
use crate::methods::settings::{SettingsGetParams, SettingsSetParams};
use crate::methods::system::SystemStatusParams;
use crate::methods::tags::{
    TagsAssignParams, TagsCreateParams, TagsDeleteParams, TagsListParams, TagsUnassignParams,
    TagsUpdateParams,
};
use crate::methods::ui::{
    UiAppearanceSetParams, UiPinsAddParams, UiPinsListParams, UiPinsRemoveParams,
    UiPinsReorderParams, UiRecentListParams, UiRecentTouchParams,
};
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
    /// `roots.create_managed`: create or adopt the NEXUS folder as a managed root.
    #[serde(rename = "roots.create_managed")]
    RootsCreateManaged(RootsCreateManagedParams),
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
    /// `files.create`: create a file or folder.
    #[serde(rename = "files.create")]
    FilesCreate(FilesCreateParams),
    /// `files.edit`: change the text of a file.
    #[serde(rename = "files.edit")]
    FilesEdit(FilesEditParams),
    /// `files.rename`: give an entry a new name in its folder.
    #[serde(rename = "files.rename")]
    FilesRename(FilesRenameParams),
    /// `files.move`: move entries into another folder.
    #[serde(rename = "files.move")]
    FilesMove(FilesMoveParams),
    /// `files.copy`: copy entries into another folder.
    #[serde(rename = "files.copy")]
    FilesCopy(FilesCopyParams),
    /// `files.delete`: move entries into the recycle bin.
    #[serde(rename = "files.delete")]
    FilesDelete(FilesDeleteParams),
    /// `ops.history`: recorded operations, newest first.
    #[serde(rename = "ops.history")]
    OpsHistory(OpsHistoryParams),
    /// `ops.get`: one operation with its steps.
    #[serde(rename = "ops.get")]
    OpsGet(OpsGetParams),
    /// `ops.undo`: reverse an earlier operation.
    #[serde(rename = "ops.undo")]
    OpsUndo(OpsUndoParams),
    /// `projects.list`: virtual collections.
    #[serde(rename = "projects.list")]
    ProjectsList(ProjectsListParams),
    /// `projects.create`: add a project.
    #[serde(rename = "projects.create")]
    ProjectsCreate(ProjectsCreateParams),
    /// `projects.update`: rename a project or change its description.
    #[serde(rename = "projects.update")]
    ProjectsUpdate(ProjectsUpdateParams),
    /// `projects.add_files`: add indexed files to a project.
    #[serde(rename = "projects.add_files")]
    ProjectsAddFiles(ProjectsAddFilesParams),
    /// `projects.remove_files`: remove files from a project.
    #[serde(rename = "projects.remove_files")]
    ProjectsRemoveFiles(ProjectsRemoveFilesParams),
    /// `search.files`: find entries by their name.
    #[serde(rename = "search.files")]
    SearchFiles(SearchFilesParams),
    /// `search.content`: find entries by words in their indexed content.
    #[serde(rename = "search.content")]
    SearchContent(SearchContentParams),
    /// `tags.list`: all tags.
    #[serde(rename = "tags.list")]
    TagsList(TagsListParams),
    /// `tags.create`: add a tag.
    #[serde(rename = "tags.create")]
    TagsCreate(TagsCreateParams),
    /// `tags.update`: rename or recolour a tag.
    #[serde(rename = "tags.update")]
    TagsUpdate(TagsUpdateParams),
    /// `tags.delete`: remove a tag and its assignments.
    #[serde(rename = "tags.delete")]
    TagsDelete(TagsDeleteParams),
    /// `tags.assign`: label entries with a tag.
    #[serde(rename = "tags.assign")]
    TagsAssign(TagsAssignParams),
    /// `tags.unassign`: remove a tag from entries.
    #[serde(rename = "tags.unassign")]
    TagsUnassign(TagsUnassignParams),
    /// `ui.appearance.set`: store the colour of an entry.
    #[serde(rename = "ui.appearance.set")]
    UiAppearanceSet(UiAppearanceSetParams),
    /// `ui.pins.list`: pinned entries.
    #[serde(rename = "ui.pins.list")]
    UiPinsList(UiPinsListParams),
    /// `ui.pins.add`: pin an entry.
    #[serde(rename = "ui.pins.add")]
    UiPinsAdd(UiPinsAddParams),
    /// `ui.pins.remove`: unpin an entry.
    #[serde(rename = "ui.pins.remove")]
    UiPinsRemove(UiPinsRemoveParams),
    /// `ui.pins.reorder`: change the order of the pins.
    #[serde(rename = "ui.pins.reorder")]
    UiPinsReorder(UiPinsReorderParams),
    /// `ui.recent.list`: recently opened entries.
    #[serde(rename = "ui.recent.list")]
    UiRecentList(UiRecentListParams),
    /// `ui.recent.touch`: remember that an entry was opened.
    #[serde(rename = "ui.recent.touch")]
    UiRecentTouch(UiRecentTouchParams),
    /// `settings.get`: read known settings.
    #[serde(rename = "settings.get")]
    SettingsGet(SettingsGetParams),
    /// `settings.set`: change one known setting.
    #[serde(rename = "settings.set")]
    SettingsSet(SettingsSetParams),
}
