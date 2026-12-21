//! Typed responses and the JSON-RPC 2.0 envelope (API.md 2).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{NEXUS_ERROR_CODE, NexusError, NexusErrorData};
use crate::methods::ai::{
    AiCancelResult, AiChatResult, AiPrepareContextResult, AiProvidersAddResult,
    AiProvidersListResult, AiProvidersRemoveResult, AiProvidersSetSecretResult,
    AiProvidersTestResult, AiProvidersUpdateResult,
};
use crate::methods::approvals::{ApprovalsDecideResult, ApprovalsListResult};
use crate::methods::audit::{AuditExportResult, AuditListResult};
use crate::methods::diagnostics::DiagnosticsReportResult;
use crate::methods::files::{
    FileMetadataDto, FilesListResult, FilesOpenExternalResult, FilesReadResult, OperationResultDto,
};
use crate::methods::grants::{GrantsListResult, GrantsSetResult};
use crate::methods::ops::{OpsGetResult, OpsHistoryResult};
use crate::methods::profiles::{
    ProfilesCreateResult, ProfilesDeleteResult, ProfilesListResult, ProfilesUpdateResult,
};
use crate::methods::projects::{
    ProjectsAddFilesResult, ProjectsCreateResult, ProjectsGetContextResult, ProjectsListResult,
    ProjectsRemoveFilesResult, ProjectsUpdateResult,
};
use crate::methods::roots::{RootDto, RootsListResult, RootsRemoveResult};
use crate::methods::search::{SearchContentResult, SearchFilesResult};
use crate::methods::session::SessionHelloResult;
use crate::methods::settings::{SettingsGetResult, SettingsSetResult};
use crate::methods::system::StatusInfo;
use crate::methods::tags::{
    TagsAssignResult, TagsCreateResult, TagsDeleteResult, TagsListResult, TagsUnassignResult,
    TagsUpdateResult,
};
use crate::methods::ui::{
    UiAppearanceSetResult, UiPinsAddResult, UiPinsListResult, UiPinsRemoveResult,
    UiPinsReorderResult, UiRecentListResult, UiRecentTouchResult,
};
use crate::methods::volumes::VolumesListResult;
use crate::request::Request;

/// An internal, typed successful protocol response.
///
/// The wire envelope ([`RpcResponse`]) serializes only the variant payload in `result`; the
/// method tag never appears on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "method", content = "result")]
pub enum Response {
    /// `session.hello`: the established session and server-determined principal.
    #[serde(rename = "session.hello")]
    SessionHello(SessionHelloResult),
    /// `system.status`: server version, uptime, and root status.
    #[serde(rename = "system.status")]
    SystemStatus(StatusInfo),
    /// `roots.list`: storage roots with their availability.
    #[serde(rename = "roots.list")]
    RootsList(RootsListResult),
    /// `roots.add`: the new storage root.
    #[serde(rename = "roots.add")]
    RootsAdd(RootDto),
    /// `roots.create_managed`: the new managed storage root.
    #[serde(rename = "roots.create_managed")]
    RootsCreateManaged(RootDto),
    /// `roots.update`: the changed storage root.
    #[serde(rename = "roots.update")]
    RootsUpdate(RootDto),
    /// `roots.remove`: the removed storage root.
    #[serde(rename = "roots.remove")]
    RootsRemove(RootsRemoveResult),
    /// `volumes.list`: available volumes.
    #[serde(rename = "volumes.list")]
    VolumesList(VolumesListResult),
    /// `files.list`: entries of a folder.
    #[serde(rename = "files.list")]
    FilesList(FilesListResult),
    /// `files.get_metadata`: properties of a file or folder.
    #[serde(rename = "files.get_metadata")]
    FilesGetMetadata(FileMetadataDto),
    /// `files.read`: content of a file.
    #[serde(rename = "files.read")]
    FilesRead(FilesReadResult),
    /// `files.open_external`: open a file with its default program.
    #[serde(rename = "files.open_external")]
    FilesOpenExternal(FilesOpenExternalResult),
    /// `files.create`: the recorded operation.
    #[serde(rename = "files.create")]
    FilesCreate(OperationResultDto),
    /// `files.edit`: the recorded operation.
    #[serde(rename = "files.edit")]
    FilesEdit(OperationResultDto),
    /// `files.rename`: the recorded operation.
    #[serde(rename = "files.rename")]
    FilesRename(OperationResultDto),
    /// `files.move`: the recorded operation.
    #[serde(rename = "files.move")]
    FilesMove(OperationResultDto),
    /// `files.copy`: the recorded operation.
    #[serde(rename = "files.copy")]
    FilesCopy(OperationResultDto),
    /// `files.delete`: the recorded operation.
    #[serde(rename = "files.delete")]
    FilesDelete(OperationResultDto),
    /// `ops.history`: recorded operations, newest first.
    #[serde(rename = "ops.history")]
    OpsHistory(OpsHistoryResult),
    /// `ops.get`: one operation with its steps.
    #[serde(rename = "ops.get")]
    OpsGet(OpsGetResult),
    /// `ops.undo`: the recorded undo operation.
    #[serde(rename = "ops.undo")]
    OpsUndo(OperationResultDto),
    /// `projects.list`: virtual collections.
    #[serde(rename = "projects.list")]
    ProjectsList(ProjectsListResult),
    /// `projects.get_context`: description, hints and files of a project.
    #[serde(rename = "projects.get_context")]
    ProjectsGetContext(ProjectsGetContextResult),
    /// `projects.create`: the new project.
    #[serde(rename = "projects.create")]
    ProjectsCreate(ProjectsCreateResult),
    /// `projects.update`: the changed project.
    #[serde(rename = "projects.update")]
    ProjectsUpdate(ProjectsUpdateResult),
    /// `projects.add_files`: the project after the change.
    #[serde(rename = "projects.add_files")]
    ProjectsAddFiles(ProjectsAddFilesResult),
    /// `projects.remove_files`: the project after the change.
    #[serde(rename = "projects.remove_files")]
    ProjectsRemoveFiles(ProjectsRemoveFilesResult),
    /// `search.files`: entries whose name matches.
    #[serde(rename = "search.files")]
    SearchFiles(SearchFilesResult),
    /// `search.content`: entries whose indexed content matches.
    #[serde(rename = "search.content")]
    SearchContent(SearchContentResult),
    /// `tags.list`: all tags.
    #[serde(rename = "tags.list")]
    TagsList(TagsListResult),
    /// `tags.create`: the new tag.
    #[serde(rename = "tags.create")]
    TagsCreate(TagsCreateResult),
    /// `tags.update`: the changed tag.
    #[serde(rename = "tags.update")]
    TagsUpdate(TagsUpdateResult),
    /// `tags.delete`: the removed tag.
    #[serde(rename = "tags.delete")]
    TagsDelete(TagsDeleteResult),
    /// `tags.assign`: how many targets received the tag.
    #[serde(rename = "tags.assign")]
    TagsAssign(TagsAssignResult),
    /// `tags.unassign`: how many targets lost the tag.
    #[serde(rename = "tags.unassign")]
    TagsUnassign(TagsUnassignResult),
    /// `ui.appearance.set`: the stored colour.
    #[serde(rename = "ui.appearance.set")]
    UiAppearanceSet(UiAppearanceSetResult),
    /// `ui.pins.list`: pinned entries.
    #[serde(rename = "ui.pins.list")]
    UiPinsList(UiPinsListResult),
    /// `ui.pins.add`: the pinned entry.
    #[serde(rename = "ui.pins.add")]
    UiPinsAdd(UiPinsAddResult),
    /// `ui.pins.remove`: whether the entry was pinned.
    #[serde(rename = "ui.pins.remove")]
    UiPinsRemove(UiPinsRemoveResult),
    /// `ui.pins.reorder`: the pins in their new order.
    #[serde(rename = "ui.pins.reorder")]
    UiPinsReorder(UiPinsReorderResult),
    /// `ui.recent.list`: recently opened entries.
    #[serde(rename = "ui.recent.list")]
    UiRecentList(UiRecentListResult),
    /// `ui.recent.touch`: when the entry was opened.
    #[serde(rename = "ui.recent.touch")]
    UiRecentTouch(UiRecentTouchResult),
    /// `settings.get`: known settings with their values.
    #[serde(rename = "settings.get")]
    SettingsGet(SettingsGetResult),
    /// `settings.set`: the stored setting.
    #[serde(rename = "settings.set")]
    SettingsSet(SettingsSetResult),
    /// `profiles.list`: agent profiles.
    #[serde(rename = "profiles.list")]
    ProfilesList(ProfilesListResult),
    /// `profiles.create`: the created agent profile.
    #[serde(rename = "profiles.create")]
    ProfilesCreate(ProfilesCreateResult),
    /// `profiles.update`: the changed agent profile.
    #[serde(rename = "profiles.update")]
    ProfilesUpdate(ProfilesUpdateResult),
    /// `profiles.delete`: the removed agent profile.
    #[serde(rename = "profiles.delete")]
    ProfilesDelete(ProfilesDeleteResult),
    /// `grants.list`: permission grants of agents.
    #[serde(rename = "grants.list")]
    GrantsList(GrantsListResult),
    /// `grants.set`: the grants of the profile on the root after the change.
    #[serde(rename = "grants.set")]
    GrantsSet(GrantsSetResult),
    /// `approvals.list`: pending approval requests.
    #[serde(rename = "approvals.list")]
    ApprovalsList(ApprovalsListResult),
    /// `approvals.decide`: the approval and operation after the decision.
    #[serde(rename = "approvals.decide")]
    ApprovalsDecide(Box<ApprovalsDecideResult>),
    /// `audit.list`: audit events, newest first.
    #[serde(rename = "audit.list")]
    AuditList(AuditListResult),
    /// `audit.export`: searchable export result or dry-run preview.
    #[serde(rename = "audit.export")]
    AuditExport(AuditExportResult),
    /// `diagnostics.report`: report folder result or dry-run preview.
    #[serde(rename = "diagnostics.report")]
    DiagnosticsReport(DiagnosticsReportResult),
    /// `ai.providers.list`: configured model providers.
    #[serde(rename = "ai.providers.list")]
    AiProvidersList(AiProvidersListResult),
    /// `ai.providers.add`: the created provider.
    #[serde(rename = "ai.providers.add")]
    AiProvidersAdd(AiProvidersAddResult),
    /// `ai.providers.update`: the changed provider.
    #[serde(rename = "ai.providers.update")]
    AiProvidersUpdate(AiProvidersUpdateResult),
    /// `ai.providers.remove`: the removed provider.
    #[serde(rename = "ai.providers.remove")]
    AiProvidersRemove(AiProvidersRemoveResult),
    /// `ai.providers.set_secret`: the provider after storing the key (without the key).
    #[serde(rename = "ai.providers.set_secret")]
    AiProvidersSetSecret(AiProvidersSetSecretResult),
    /// `ai.providers.test`: provider reachable, model list and duration.
    #[serde(rename = "ai.providers.test")]
    AiProvidersTest(AiProvidersTestResult),
    /// `ai.prepare_context`: preview of files, skipped entries and missing keys.
    #[serde(rename = "ai.prepare_context")]
    AiPrepareContext(AiPrepareContextResult),
    /// `ai.chat`: the request was accepted; chunks arrive as events.
    #[serde(rename = "ai.chat")]
    AiChat(AiChatResult),
    /// `ai.cancel`: whether a running request was cancelled.
    #[serde(rename = "ai.cancel")]
    AiCancel(AiCancelResult),
}

impl Response {
    /// Serializes only the method-specific payload, the content of `result` on the wire.
    ///
    /// # Errors
    /// Fails if the payload cannot be represented as JSON.
    pub fn into_result(self) -> serde_json::Result<Value> {
        let mut tagged = serde_json::to_value(self)?;
        Ok(tagged["result"].take())
    }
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

/// A JSON-RPC request identifier: a number or a string (API.md 2).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum RpcId {
    /// Numeric identifier.
    Number(u64),
    /// Text identifier.
    String(String),
}

impl From<u64> for RpcId {
    fn from(value: u64) -> Self {
        Self::Number(value)
    }
}

impl From<String> for RpcId {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for RpcId {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

/// A JSON-RPC request envelope.
///
/// Serialized form: `{"jsonrpc": "2.0", "id": 1, "method": "system.status", "params": {}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RpcRequest {
    /// The JSON-RPC protocol version.
    pub jsonrpc: JsonRpcVersion,
    /// Correlation identifier chosen by the client.
    pub id: RpcId,
    /// The typed request.
    #[serde(flatten)]
    pub request: Request,
}

/// A successful JSON-RPC response envelope.
///
/// Serialized form: `{"jsonrpc": "2.0", "id": 1, "result": {...}}`. `result` contains only the
/// method-specific payload (for `system.status` that is [`StatusInfo`]); the method is implied by
/// the request. `id` is `null` when the request could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RpcResponse<T> {
    /// The JSON-RPC protocol version.
    pub jsonrpc: JsonRpcVersion,
    /// Correlation identifier copied from the request, or `null` if it was unreadable.
    pub id: Option<RpcId>,
    /// The method-specific result payload.
    pub result: T,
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
/// Serialized form: `{"jsonrpc": "2.0", "id": 17, "error": {...}}`. `id` is `null` when the
/// request could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RpcErrorResponse {
    /// The JSON-RPC protocol version.
    pub jsonrpc: JsonRpcVersion,
    /// Correlation identifier copied from the request, or `null` if it was unreadable.
    pub id: Option<RpcId>,
    /// The error object.
    pub error: RpcError,
}
