//! The versioned interface contract of NEXUS FS.
//!
//! This crate defines request and response types, method names, error codes, IDs, and
//! JSON-schema generation for the protocol. It contains no business logic.
//!
//! The wire format is JSON-RPC 2.0 (API.md 2). [`Request`] is a typed enum tagged with the
//! method name; [`Response`] is the internal typed result. [`RpcRequest`], [`RpcResponse`], and
//! [`RpcErrorResponse`] form the wire envelope. A success response carries only the
//! method-specific result payload and never a `method` member.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod context;
pub mod error;
pub mod events;
pub mod ids;
pub mod methods;
pub mod request;
pub mod response;
pub mod schema;
pub mod version;

pub use context::{ClientInfo, Principal, RequestContext};
pub use error::{ErrorCode, NEXUS_ERROR_CODE, NexusError, NexusErrorData};
pub use events::Event;
pub use ids::{FileId, OperationId, RootId, SessionId};
pub use methods::ai::{
    AiCancelParams, AiCancelResult, AiChatMessageDto, AiChatParams, AiChatResult, AiContextFileDto,
    AiContextFileRef, AiContextSkipReason, AiMissingKey, AiPrepareContextParams,
    AiPrepareContextResult, AiProviderDto, AiProviderKindDto, AiProviderLocalityDto,
    AiProvidersAddParams, AiProvidersAddResult, AiProvidersListParams, AiProvidersListResult,
    AiProvidersRemoveParams, AiProvidersRemoveResult, AiProvidersSetSecretParams,
    AiProvidersSetSecretResult, AiProvidersTestParams, AiProvidersTestResult,
    AiProvidersUpdateParams, AiProvidersUpdateResult, AiSkippedFileDto,
};
pub use methods::approvals::{
    ApprovalDecision, ApprovalDiffDto, ApprovalDto, ApprovalPathDto, ApprovalPreviewDto,
    ApprovalReasonDto, ApprovalRiskDto, ApprovalSizesDto, ApprovalStatsDto, ApprovalStatusDto,
    ApprovalsDecideParams, ApprovalsDecideResult, ApprovalsListParams, ApprovalsListResult,
};
pub use methods::audit::{
    AuditEventDto, AuditEventTypeDto, AuditExportParams, AuditExportResult, AuditListParams,
    AuditListResult,
};
pub use methods::diagnostics::{DiagnosticsReportParams, DiagnosticsReportResult};
pub use methods::files::{
    ConflictPolicy, ContentEncoding, CreateKind, FileEntryDto, FileFilter, FileKind,
    FileMetadataDto, FileSort, FilesCopyParams, FilesCreateParams, FilesDeleteParams,
    FilesEditParams, FilesGetMetadataParams, FilesListParams, FilesListResult, FilesMoveParams,
    FilesOpenExternalParams, FilesOpenExternalResult, FilesReadParams, FilesReadResult,
    FilesRenameParams, OperationActionDto, OperationItemDto, OperationItemStatusDto,
    OperationResultDto, OperationStatusDto, PathRef, ReadEncoding, SortOrder, TextEdit,
};
pub use methods::grants::{
    GrantDto, GrantModeDto, GrantsListParams, GrantsListResult, GrantsSetParams, GrantsSetResult,
    PermissionDto,
};
pub use methods::ops::{
    OperationDetailDto, OperationItemDetailDto, OperationKindDto, OperationSummaryDto,
    OpsGetParams, OpsGetResult, OpsHistoryParams, OpsHistoryResult, OpsUndoParams,
};
pub use methods::profiles::{
    AgentProfileDto, ProfilesCreateParams, ProfilesCreateResult, ProfilesDeleteParams,
    ProfilesDeleteResult, ProfilesListParams, ProfilesListResult, ProfilesUpdateParams,
    ProfilesUpdateResult,
};
pub use methods::projects::{
    ProjectDto, ProjectFileDto, ProjectRole, ProjectsAddFilesParams, ProjectsAddFilesResult,
    ProjectsCreateParams, ProjectsCreateResult, ProjectsGetContextParams, ProjectsGetContextResult,
    ProjectsListParams, ProjectsListResult, ProjectsRemoveFilesParams, ProjectsRemoveFilesResult,
    ProjectsUpdateParams, ProjectsUpdateResult,
};
pub use methods::roots::{
    RootDto, RootKind, RootStatus, RootsAddParams, RootsCreateManagedParams, RootsListParams,
    RootsListResult, RootsRemoveParams, RootsRemoveResult, RootsUpdateParams,
};
pub use methods::search::{
    SearchContentParams, SearchContentResult, SearchFilesParams, SearchFilesResult, SearchFilter,
    SearchHitDto, SearchMatch, SearchResult, SearchSort,
};
pub use methods::session::{
    ClientDisplayDto, ClientHelloDto, ClientKind, SessionHelloParams, SessionHelloResult,
};
pub use methods::settings::{
    SettingDto, SettingValue, SettingsGetParams, SettingsGetResult, SettingsSetParams,
    SettingsSetResult,
};
pub use methods::system::{
    IndexStatusInfo, RecoveryStatusInfo, SnapshotStatusInfo, StatusInfo, SystemStatusParams,
};
pub use methods::tags::{
    TagDto, TagsAssignParams, TagsAssignResult, TagsCreateParams, TagsCreateResult,
    TagsDeleteParams, TagsDeleteResult, TagsListParams, TagsListResult, TagsUnassignParams,
    TagsUnassignResult, TagsUpdateParams, TagsUpdateResult,
};
pub use methods::ui::{
    PinPlacement, PinnedEntryDto, RecentEntryDto, UiAppearanceSetParams, UiAppearanceSetResult,
    UiColor, UiPinsAddParams, UiPinsAddResult, UiPinsListParams, UiPinsListResult,
    UiPinsRemoveParams, UiPinsRemoveResult, UiPinsReorderParams, UiPinsReorderResult,
    UiRecentListParams, UiRecentListResult, UiRecentTouchParams, UiRecentTouchResult,
};
pub use methods::volumes::{FsType, VolumeDto, VolumesListParams, VolumesListResult};
pub use request::Request;
pub use response::{
    JsonRpcVersion, Response, RpcError, RpcErrorResponse, RpcId, RpcRequest, RpcResponse,
};
pub use schema::all_schemas;
pub use version::{PROTOCOL_VERSION, PROTOCOL_VERSION_STRING, protocol_version_string};

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}

    #[test]
    fn protocol_version_string_matches_constant() {
        assert_eq!(
            super::protocol_version_string(),
            super::PROTOCOL_VERSION_STRING
        );
        assert_eq!(super::PROTOCOL_VERSION, (1, 0));
    }
}
