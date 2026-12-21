//! JSON-schema export for every public protocol type (D-110).
//!
//! The schemas are the single source for generated TypeScript types and MCP tool schemas.

use schemars::{Schema, schema_for};

use crate::error::{ErrorCode, NexusError, NexusErrorData};
use crate::events::Event;
use crate::ids::{FileId, OperationId, RootId, SessionId};
use crate::methods::ai::{
    AiCancelParams, AiCancelResult, AiChatMessageDto, AiChatParams, AiChatResult, AiContextFileDto,
    AiContextFileRef, AiContextSkipReason, AiMissingKey, AiPrepareContextParams,
    AiPrepareContextResult, AiProviderDto, AiProviderKindDto, AiProviderLocalityDto,
    AiProvidersAddParams, AiProvidersAddResult, AiProvidersListParams, AiProvidersListResult,
    AiProvidersRemoveParams, AiProvidersRemoveResult, AiProvidersSetSecretParams,
    AiProvidersSetSecretResult, AiProvidersTestParams, AiProvidersTestResult,
    AiProvidersUpdateParams, AiProvidersUpdateResult, AiSkippedFileDto,
};
use crate::methods::approvals::{
    ApprovalDecision, ApprovalDiffDto, ApprovalDto, ApprovalPathDto, ApprovalPreviewDto,
    ApprovalReasonDto, ApprovalRiskDto, ApprovalSizesDto, ApprovalStatsDto, ApprovalStatusDto,
    ApprovalsDecideParams, ApprovalsDecideResult, ApprovalsListParams, ApprovalsListResult,
};
use crate::methods::audit::{
    AuditEventDto, AuditEventTypeDto, AuditExportParams, AuditExportResult, AuditListParams,
    AuditListResult,
};
use crate::methods::diagnostics::{DiagnosticsReportParams, DiagnosticsReportResult};
use crate::methods::files::{
    ConflictPolicy, ContentEncoding, CreateKind, FileEntryDto, FileFilter, FileKind,
    FileMetadataDto, FileSort, FilesCopyParams, FilesCreateParams, FilesDeleteParams,
    FilesEditParams, FilesGetMetadataParams, FilesListParams, FilesListResult, FilesMoveParams,
    FilesOpenExternalParams, FilesOpenExternalResult, FilesReadParams, FilesReadResult,
    FilesRenameParams, OperationActionDto, OperationItemDto, OperationItemStatusDto,
    OperationResultDto, OperationStatusDto, PathRef, ReadEncoding, SortOrder, TextEdit,
};
use crate::methods::grants::{
    GrantDto, GrantModeDto, GrantsListParams, GrantsListResult, GrantsSetParams, GrantsSetResult,
    PermissionDto,
};
use crate::methods::ops::{
    OperationDetailDto, OperationItemDetailDto, OperationKindDto, OperationSummaryDto,
    OpsGetParams, OpsGetResult, OpsHistoryParams, OpsHistoryResult, OpsUndoParams,
};
use crate::methods::profiles::{
    AgentProfileDto, ProfilesCreateParams, ProfilesCreateResult, ProfilesDeleteParams,
    ProfilesDeleteResult, ProfilesListParams, ProfilesListResult, ProfilesUpdateParams,
    ProfilesUpdateResult,
};
use crate::methods::projects::{
    ProjectDto, ProjectFileDto, ProjectRole, ProjectsAddFilesParams, ProjectsAddFilesResult,
    ProjectsCreateParams, ProjectsCreateResult, ProjectsGetContextParams, ProjectsGetContextResult,
    ProjectsListParams, ProjectsListResult, ProjectsRemoveFilesParams, ProjectsRemoveFilesResult,
    ProjectsUpdateParams, ProjectsUpdateResult,
};
use crate::methods::roots::{
    RootDto, RootKind, RootStatus, RootsAddParams, RootsCreateManagedParams, RootsListParams,
    RootsListResult, RootsRemoveParams, RootsRemoveResult, RootsUpdateParams,
};
use crate::methods::search::{
    SearchContentParams, SearchFilesParams, SearchFilter, SearchHitDto, SearchMatch, SearchResult,
    SearchSort,
};
use crate::methods::session::{
    ClientDisplayDto, ClientHelloDto, ClientKind, SessionHelloParams, SessionHelloResult,
};
use crate::methods::settings::{
    SettingDto, SettingValue, SettingsGetParams, SettingsGetResult, SettingsSetParams,
    SettingsSetResult,
};
use crate::methods::system::{
    IndexStatusInfo, RecoveryStatusInfo, SnapshotStatusInfo, StatusInfo, SystemStatusParams,
};
use crate::methods::tags::{
    TagDto, TagsAssignParams, TagsAssignResult, TagsCreateParams, TagsCreateResult,
    TagsDeleteParams, TagsDeleteResult, TagsListParams, TagsListResult, TagsUnassignParams,
    TagsUnassignResult, TagsUpdateParams, TagsUpdateResult,
};
use crate::methods::ui::{
    PinPlacement, PinnedEntryDto, RecentEntryDto, UiAppearanceSetParams, UiAppearanceSetResult,
    UiColor, UiPinsAddParams, UiPinsAddResult, UiPinsListParams, UiPinsListResult,
    UiPinsRemoveParams, UiPinsRemoveResult, UiPinsReorderParams, UiPinsReorderResult,
    UiRecentListParams, UiRecentListResult, UiRecentTouchParams, UiRecentTouchResult,
};
use crate::methods::volumes::{FsType, VolumeDto, VolumesListParams, VolumesListResult};
use crate::request::Request;
use crate::response::{
    JsonRpcVersion, Response, RpcError, RpcErrorResponse, RpcId, RpcRequest, RpcResponse,
};

/// Returns the JSON schema of every public protocol type.
///
/// Names are stable Rust type names and are used as file names by the schema exporter (S1-09).
#[must_use]
pub fn all_schemas() -> Vec<(&'static str, Schema)> {
    vec![
        ("ErrorCode", schema_for!(ErrorCode)),
        ("NexusError", schema_for!(NexusError)),
        ("NexusErrorData", schema_for!(NexusErrorData)),
        ("RootId", schema_for!(RootId)),
        ("FileId", schema_for!(FileId)),
        ("OperationId", schema_for!(OperationId)),
        ("SessionId", schema_for!(SessionId)),
        ("ClientKind", schema_for!(ClientKind)),
        ("ClientDisplayDto", schema_for!(ClientDisplayDto)),
        ("ClientHelloDto", schema_for!(ClientHelloDto)),
        ("SessionHelloParams", schema_for!(SessionHelloParams)),
        ("SessionHelloResult", schema_for!(SessionHelloResult)),
        ("SystemStatusParams", schema_for!(SystemStatusParams)),
        ("StatusInfo", schema_for!(StatusInfo)),
        ("IndexStatusInfo", schema_for!(IndexStatusInfo)),
        ("SnapshotStatusInfo", schema_for!(SnapshotStatusInfo)),
        ("RecoveryStatusInfo", schema_for!(RecoveryStatusInfo)),
        ("Event", schema_for!(Event)),
        ("RootKind", schema_for!(RootKind)),
        ("RootStatus", schema_for!(RootStatus)),
        ("RootDto", schema_for!(RootDto)),
        ("RootsListParams", schema_for!(RootsListParams)),
        ("RootsListResult", schema_for!(RootsListResult)),
        ("RootsAddParams", schema_for!(RootsAddParams)),
        (
            "RootsCreateManagedParams",
            schema_for!(RootsCreateManagedParams),
        ),
        ("RootsUpdateParams", schema_for!(RootsUpdateParams)),
        ("RootsRemoveParams", schema_for!(RootsRemoveParams)),
        ("RootsRemoveResult", schema_for!(RootsRemoveResult)),
        ("FsType", schema_for!(FsType)),
        ("VolumeDto", schema_for!(VolumeDto)),
        ("VolumesListParams", schema_for!(VolumesListParams)),
        ("VolumesListResult", schema_for!(VolumesListResult)),
        ("ContentEncoding", schema_for!(ContentEncoding)),
        ("FileEntryDto", schema_for!(FileEntryDto)),
        ("FileFilter", schema_for!(FileFilter)),
        ("FileKind", schema_for!(FileKind)),
        ("FileMetadataDto", schema_for!(FileMetadataDto)),
        ("FileSort", schema_for!(FileSort)),
        (
            "FilesGetMetadataParams",
            schema_for!(FilesGetMetadataParams),
        ),
        ("FilesListParams", schema_for!(FilesListParams)),
        ("FilesListResult", schema_for!(FilesListResult)),
        (
            "FilesOpenExternalParams",
            schema_for!(FilesOpenExternalParams),
        ),
        (
            "FilesOpenExternalResult",
            schema_for!(FilesOpenExternalResult),
        ),
        ("FilesReadParams", schema_for!(FilesReadParams)),
        ("FilesReadResult", schema_for!(FilesReadResult)),
        ("ConflictPolicy", schema_for!(ConflictPolicy)),
        ("CreateKind", schema_for!(CreateKind)),
        ("FilesCreateParams", schema_for!(FilesCreateParams)),
        ("TextEdit", schema_for!(TextEdit)),
        ("FilesEditParams", schema_for!(FilesEditParams)),
        ("FilesRenameParams", schema_for!(FilesRenameParams)),
        ("FilesMoveParams", schema_for!(FilesMoveParams)),
        ("FilesCopyParams", schema_for!(FilesCopyParams)),
        ("FilesDeleteParams", schema_for!(FilesDeleteParams)),
        ("OperationStatusDto", schema_for!(OperationStatusDto)),
        ("OperationActionDto", schema_for!(OperationActionDto)),
        (
            "OperationItemStatusDto",
            schema_for!(OperationItemStatusDto),
        ),
        ("OperationItemDto", schema_for!(OperationItemDto)),
        ("OperationResultDto", schema_for!(OperationResultDto)),
        ("OperationKindDto", schema_for!(OperationKindDto)),
        ("OperationSummaryDto", schema_for!(OperationSummaryDto)),
        (
            "OperationItemDetailDto",
            schema_for!(OperationItemDetailDto),
        ),
        ("OperationDetailDto", schema_for!(OperationDetailDto)),
        ("OpsHistoryParams", schema_for!(OpsHistoryParams)),
        ("OpsHistoryResult", schema_for!(OpsHistoryResult)),
        ("OpsGetParams", schema_for!(OpsGetParams)),
        ("OpsGetResult", schema_for!(OpsGetResult)),
        ("OpsUndoParams", schema_for!(OpsUndoParams)),
        ("ProjectRole", schema_for!(ProjectRole)),
        ("ProjectFileDto", schema_for!(ProjectFileDto)),
        ("ProjectDto", schema_for!(ProjectDto)),
        ("ProjectsListParams", schema_for!(ProjectsListParams)),
        ("ProjectsListResult", schema_for!(ProjectsListResult)),
        (
            "ProjectsGetContextParams",
            schema_for!(ProjectsGetContextParams),
        ),
        (
            "ProjectsGetContextResult",
            schema_for!(ProjectsGetContextResult),
        ),
        ("ProjectsCreateParams", schema_for!(ProjectsCreateParams)),
        ("ProjectsCreateResult", schema_for!(ProjectsCreateResult)),
        ("ProjectsUpdateParams", schema_for!(ProjectsUpdateParams)),
        ("ProjectsUpdateResult", schema_for!(ProjectsUpdateResult)),
        (
            "ProjectsAddFilesParams",
            schema_for!(ProjectsAddFilesParams),
        ),
        (
            "ProjectsAddFilesResult",
            schema_for!(ProjectsAddFilesResult),
        ),
        (
            "ProjectsRemoveFilesParams",
            schema_for!(ProjectsRemoveFilesParams),
        ),
        (
            "ProjectsRemoveFilesResult",
            schema_for!(ProjectsRemoveFilesResult),
        ),
        ("SettingDto", schema_for!(SettingDto)),
        ("SettingValue", schema_for!(SettingValue)),
        ("SettingsGetParams", schema_for!(SettingsGetParams)),
        ("SettingsGetResult", schema_for!(SettingsGetResult)),
        ("SettingsSetParams", schema_for!(SettingsSetParams)),
        ("SettingsSetResult", schema_for!(SettingsSetResult)),
        ("PathRef", schema_for!(PathRef)),
        ("ReadEncoding", schema_for!(ReadEncoding)),
        ("SortOrder", schema_for!(SortOrder)),
        ("SearchSort", schema_for!(SearchSort)),
        ("SearchMatch", schema_for!(SearchMatch)),
        ("SearchFilter", schema_for!(SearchFilter)),
        ("SearchFilesParams", schema_for!(SearchFilesParams)),
        ("SearchContentParams", schema_for!(SearchContentParams)),
        ("SearchHitDto", schema_for!(SearchHitDto)),
        ("SearchResult", schema_for!(SearchResult)),
        ("TagDto", schema_for!(TagDto)),
        ("TagsListParams", schema_for!(TagsListParams)),
        ("TagsListResult", schema_for!(TagsListResult)),
        ("TagsCreateParams", schema_for!(TagsCreateParams)),
        ("TagsCreateResult", schema_for!(TagsCreateResult)),
        ("TagsUpdateParams", schema_for!(TagsUpdateParams)),
        ("TagsUpdateResult", schema_for!(TagsUpdateResult)),
        ("TagsDeleteParams", schema_for!(TagsDeleteParams)),
        ("TagsDeleteResult", schema_for!(TagsDeleteResult)),
        ("TagsAssignParams", schema_for!(TagsAssignParams)),
        ("TagsAssignResult", schema_for!(TagsAssignResult)),
        ("TagsUnassignParams", schema_for!(TagsUnassignParams)),
        ("TagsUnassignResult", schema_for!(TagsUnassignResult)),
        ("UiColor", schema_for!(UiColor)),
        ("PinPlacement", schema_for!(PinPlacement)),
        ("UiAppearanceSetParams", schema_for!(UiAppearanceSetParams)),
        ("UiAppearanceSetResult", schema_for!(UiAppearanceSetResult)),
        ("PinnedEntryDto", schema_for!(PinnedEntryDto)),
        ("UiPinsListParams", schema_for!(UiPinsListParams)),
        ("UiPinsListResult", schema_for!(UiPinsListResult)),
        ("UiPinsAddParams", schema_for!(UiPinsAddParams)),
        ("UiPinsAddResult", schema_for!(UiPinsAddResult)),
        ("UiPinsRemoveParams", schema_for!(UiPinsRemoveParams)),
        ("UiPinsRemoveResult", schema_for!(UiPinsRemoveResult)),
        ("UiPinsReorderParams", schema_for!(UiPinsReorderParams)),
        ("UiPinsReorderResult", schema_for!(UiPinsReorderResult)),
        ("UiRecentListParams", schema_for!(UiRecentListParams)),
        ("RecentEntryDto", schema_for!(RecentEntryDto)),
        ("UiRecentListResult", schema_for!(UiRecentListResult)),
        ("UiRecentTouchParams", schema_for!(UiRecentTouchParams)),
        ("UiRecentTouchResult", schema_for!(UiRecentTouchResult)),
        ("AgentProfileDto", schema_for!(AgentProfileDto)),
        ("ProfilesListParams", schema_for!(ProfilesListParams)),
        ("ProfilesListResult", schema_for!(ProfilesListResult)),
        ("ProfilesCreateParams", schema_for!(ProfilesCreateParams)),
        ("ProfilesCreateResult", schema_for!(ProfilesCreateResult)),
        ("ProfilesUpdateParams", schema_for!(ProfilesUpdateParams)),
        ("ProfilesUpdateResult", schema_for!(ProfilesUpdateResult)),
        ("ProfilesDeleteParams", schema_for!(ProfilesDeleteParams)),
        ("ProfilesDeleteResult", schema_for!(ProfilesDeleteResult)),
        ("PermissionDto", schema_for!(PermissionDto)),
        ("GrantModeDto", schema_for!(GrantModeDto)),
        ("GrantDto", schema_for!(GrantDto)),
        ("GrantsListParams", schema_for!(GrantsListParams)),
        ("GrantsListResult", schema_for!(GrantsListResult)),
        ("GrantsSetParams", schema_for!(GrantsSetParams)),
        ("GrantsSetResult", schema_for!(GrantsSetResult)),
        ("ApprovalRiskDto", schema_for!(ApprovalRiskDto)),
        ("ApprovalStatusDto", schema_for!(ApprovalStatusDto)),
        ("ApprovalDecision", schema_for!(ApprovalDecision)),
        ("ApprovalPathDto", schema_for!(ApprovalPathDto)),
        ("ApprovalSizesDto", schema_for!(ApprovalSizesDto)),
        ("ApprovalStatsDto", schema_for!(ApprovalStatsDto)),
        ("ApprovalDiffDto", schema_for!(ApprovalDiffDto)),
        ("ApprovalReasonDto", schema_for!(ApprovalReasonDto)),
        ("ApprovalPreviewDto", schema_for!(ApprovalPreviewDto)),
        ("ApprovalDto", schema_for!(ApprovalDto)),
        ("ApprovalsListParams", schema_for!(ApprovalsListParams)),
        ("ApprovalsListResult", schema_for!(ApprovalsListResult)),
        ("ApprovalsDecideParams", schema_for!(ApprovalsDecideParams)),
        ("ApprovalsDecideResult", schema_for!(ApprovalsDecideResult)),
        ("AuditEventTypeDto", schema_for!(AuditEventTypeDto)),
        ("AuditEventDto", schema_for!(AuditEventDto)),
        ("AuditListParams", schema_for!(AuditListParams)),
        ("AuditListResult", schema_for!(AuditListResult)),
        ("AuditExportParams", schema_for!(AuditExportParams)),
        ("AuditExportResult", schema_for!(AuditExportResult)),
        (
            "DiagnosticsReportParams",
            schema_for!(DiagnosticsReportParams),
        ),
        (
            "DiagnosticsReportResult",
            schema_for!(DiagnosticsReportResult),
        ),
        ("AiProviderKindDto", schema_for!(AiProviderKindDto)),
        ("AiProviderLocalityDto", schema_for!(AiProviderLocalityDto)),
        ("AiProviderDto", schema_for!(AiProviderDto)),
        ("AiProvidersListParams", schema_for!(AiProvidersListParams)),
        ("AiProvidersListResult", schema_for!(AiProvidersListResult)),
        ("AiProvidersAddParams", schema_for!(AiProvidersAddParams)),
        ("AiProvidersAddResult", schema_for!(AiProvidersAddResult)),
        (
            "AiProvidersUpdateParams",
            schema_for!(AiProvidersUpdateParams),
        ),
        (
            "AiProvidersUpdateResult",
            schema_for!(AiProvidersUpdateResult),
        ),
        (
            "AiProvidersRemoveParams",
            schema_for!(AiProvidersRemoveParams),
        ),
        (
            "AiProvidersRemoveResult",
            schema_for!(AiProvidersRemoveResult),
        ),
        (
            "AiProvidersSetSecretParams",
            schema_for!(AiProvidersSetSecretParams),
        ),
        (
            "AiProvidersSetSecretResult",
            schema_for!(AiProvidersSetSecretResult),
        ),
        ("AiProvidersTestParams", schema_for!(AiProvidersTestParams)),
        ("AiProvidersTestResult", schema_for!(AiProvidersTestResult)),
        ("AiContextFileRef", schema_for!(AiContextFileRef)),
        (
            "AiPrepareContextParams",
            schema_for!(AiPrepareContextParams),
        ),
        ("AiContextSkipReason", schema_for!(AiContextSkipReason)),
        ("AiContextFileDto", schema_for!(AiContextFileDto)),
        ("AiSkippedFileDto", schema_for!(AiSkippedFileDto)),
        ("AiMissingKey", schema_for!(AiMissingKey)),
        (
            "AiPrepareContextResult",
            schema_for!(AiPrepareContextResult),
        ),
        ("AiChatMessageDto", schema_for!(AiChatMessageDto)),
        ("AiChatParams", schema_for!(AiChatParams)),
        ("AiChatResult", schema_for!(AiChatResult)),
        ("AiCancelParams", schema_for!(AiCancelParams)),
        ("AiCancelResult", schema_for!(AiCancelResult)),
        ("Request", schema_for!(Request)),
        ("Response", schema_for!(Response)),
        ("JsonRpcVersion", schema_for!(JsonRpcVersion)),
        ("RpcId", schema_for!(RpcId)),
        ("RpcRequest", schema_for!(RpcRequest)),
        ("RpcResponse", schema_for!(RpcResponse<StatusInfo>)),
        ("RpcError", schema_for!(RpcError)),
        ("RpcErrorResponse", schema_for!(RpcErrorResponse)),
    ]
}
