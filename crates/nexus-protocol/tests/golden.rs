//! Contract tests against the golden files in `tests/golden/` (API.md 9).

use nexus_protocol::{
    AgentProfileDto, AiCancelParams, AiCancelResult, AiChatMessageDto, AiChatParams, AiChatResult,
    AiContextFileDto, AiContextFileRef, AiContextSkipReason, AiMissingKey, AiPrepareContextParams,
    AiPrepareContextResult, AiProviderDto, AiProviderKindDto, AiProviderLocalityDto,
    AiProvidersAddParams, AiProvidersAddResult, AiProvidersListParams, AiProvidersListResult,
    AiProvidersRemoveParams, AiProvidersRemoveResult, AiProvidersSetSecretParams,
    AiProvidersSetSecretResult, AiProvidersTestParams, AiProvidersTestResult,
    AiProvidersUpdateParams, AiProvidersUpdateResult, AiSkippedFileDto, ApprovalDecision,
    ApprovalDiffDto, ApprovalDto, ApprovalPathDto, ApprovalPreviewDto, ApprovalReasonDto,
    ApprovalRiskDto, ApprovalSizesDto, ApprovalStatsDto, ApprovalStatusDto, ApprovalsDecideParams,
    ApprovalsDecideResult, ApprovalsListParams, ApprovalsListResult, AuditEventDto,
    AuditEventTypeDto, AuditExportParams, AuditExportResult, AuditListParams, AuditListResult,
    ClientDisplayDto, ClientHelloDto, ClientKind, ConflictPolicy, ContentEncoding, CreateKind,
    DiagnosticsReportParams, DiagnosticsReportResult, ErrorCode, FileEntryDto, FileFilter, FileId,
    FileKind, FileMetadataDto, FileSort, FilesCopyParams, FilesCreateParams, FilesDeleteParams,
    FilesEditParams, FilesGetMetadataParams, FilesListParams, FilesListResult, FilesMoveParams,
    FilesOpenExternalParams, FilesOpenExternalResult, FilesReadParams, FilesReadResult,
    FilesRenameParams, FsType, GrantDto, GrantModeDto, GrantsListParams, GrantsListResult,
    GrantsSetParams, GrantsSetResult, IndexStatusInfo, JsonRpcVersion, NexusError,
    OperationActionDto, OperationDetailDto, OperationId, OperationItemDetailDto, OperationItemDto,
    OperationItemStatusDto, OperationKindDto, OperationResultDto, OperationStatusDto,
    OperationSummaryDto, OpsGetParams, OpsGetResult, OpsHistoryParams, OpsHistoryResult,
    OpsUndoParams, PathRef, PermissionDto, PinPlacement, PinnedEntryDto, ProfilesCreateParams,
    ProfilesCreateResult, ProfilesDeleteParams, ProfilesDeleteResult, ProfilesListParams,
    ProfilesListResult, ProfilesUpdateParams, ProfilesUpdateResult, ProjectDto, ProjectFileDto,
    ProjectRole, ProjectsAddFilesParams, ProjectsAddFilesResult, ProjectsCreateParams,
    ProjectsCreateResult, ProjectsGetContextParams, ProjectsGetContextResult, ProjectsListParams,
    ProjectsListResult, ProjectsRemoveFilesParams, ProjectsRemoveFilesResult, ProjectsUpdateParams,
    ProjectsUpdateResult, ReadEncoding, RecentEntryDto, Request, Response, RootDto, RootId,
    RootKind, RootStatus, RootsAddParams, RootsCreateManagedParams, RootsListParams,
    RootsListResult, RootsRemoveParams, RootsRemoveResult, RootsUpdateParams, RpcError,
    RpcErrorResponse, RpcId, RpcRequest, RpcResponse, SearchContentParams, SearchFilesParams,
    SearchFilter, SearchHitDto, SearchMatch, SearchResult, SearchSort, SessionHelloParams,
    SessionHelloResult, SessionId, SettingDto, SettingValue, SettingsGetParams, SettingsGetResult,
    SettingsSetParams, SettingsSetResult, SortOrder, StatusInfo, SystemStatusParams, TagDto,
    TagsAssignParams, TagsAssignResult, TagsCreateParams, TagsCreateResult, TagsDeleteParams,
    TagsDeleteResult, TagsListParams, TagsListResult, TagsUnassignParams, TagsUnassignResult,
    TagsUpdateParams, TagsUpdateResult, TextEdit, UiAppearanceSetParams, UiAppearanceSetResult,
    UiColor, UiPinsAddParams, UiPinsAddResult, UiPinsListParams, UiPinsListResult,
    UiPinsRemoveParams, UiPinsRemoveResult, UiPinsReorderParams, UiPinsReorderResult,
    UiRecentListParams, UiRecentListResult, UiRecentTouchParams, UiRecentTouchResult, VolumeDto,
    VolumesListParams, VolumesListResult,
};
use serde::Serialize;
use serde_json::{Value, json};

fn assert_matches_golden<T: Serialize>(actual: &T, golden: &str) {
    let actual: Value = serde_json::to_value(actual).expect("serialize actual value");
    let expected: Value = serde_json::from_str(golden).expect("parse golden file");
    assert_eq!(actual, expected);
}

fn status_info() -> StatusInfo {
    StatusInfo {
        server_version: "0.1.0".to_owned(),
        protocol_version: "1.0".to_owned(),
        uptime_ms: 123_456,
        roots_online: 2,
        roots_total: 3,
        index: None,
        snapshots: None,
        recovery: None,
    }
}

#[test]
fn session_hello_matches_golden() {
    let session_id = SessionId::from_uuid(
        uuid::Uuid::parse_str("01900000-0000-7000-8000-0000000000ef").expect("valid session id"),
    );
    check_method(
        Request::SessionHello(SessionHelloParams {
            protocol_version: "1.0".to_owned(),
            client: ClientHelloDto {
                kind: ClientKind::Desktop,
                name: "nexus-desktop".to_owned(),
                version: "0.1.0".to_owned(),
                display: None,
            },
            agent_profile: None,
        }),
        Response::SessionHello(SessionHelloResult {
            session_id,
            server_version: "0.1.0".to_owned(),
            protocol_version: "1.0".to_owned(),
            principal: "user:desktop".to_owned(),
            capabilities: vec![
                "session.hello".to_owned(),
                "system.status".to_owned(),
                "roots.list".to_owned(),
            ],
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The first message must be session.hello",
        ),
        [
            include_str!("golden/session.hello.request.json"),
            include_str!("golden/session.hello.response.json"),
            include_str!("golden/session.hello.error.json"),
        ],
    );
}

#[test]
fn session_hello_rejects_unknown_fields() {
    let json = json!({
        "method": "session.hello",
        "params": {
            "protocol_version": "1.0",
            "client": {
                "kind": "mcp",
                "name": "nexus-mcp",
                "version": "0.1.0"
            },
            "agent_profile": "coding",
            "principal": "user:desktop"
        }
    });
    assert!(serde_json::from_value::<Request>(json).is_err());
}

#[test]
fn system_status_request_matches_golden() {
    let request = RpcRequest {
        jsonrpc: JsonRpcVersion::V2,
        id: RpcId::Number(1),
        request: Request::SystemStatus(SystemStatusParams {}),
    };

    assert_matches_golden(&request, include_str!("golden/system.status.request.json"));
}

#[test]
fn system_status_response_matches_golden() {
    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::Number(1)),
        result: status_info(),
    };

    let value = serde_json::to_value(&response).expect("serialize response");
    assert!(
        value.get("method").is_none(),
        "success responses must not contain a method member"
    );
    assert_matches_golden(
        &response,
        include_str!("golden/system.status.response.json"),
    );
}

#[test]
fn system_status_error_matches_golden() {
    let error = NexusError::new(
        ErrorCode::PathOutsideRoot,
        "Path is outside of allowed roots",
    )
    .with_details(json!({ "path": "C:\\Windows" }));
    let response = RpcErrorResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::Number(17)),
        error: RpcError::from(error),
    };

    let value = serde_json::to_value(&response).expect("serialize error response");
    assert!(
        value.get("method").is_none(),
        "error responses must not contain a method member"
    );
    assert_matches_golden(&response, include_str!("golden/system.status.error.json"));
}

#[test]
fn golden_request_deserializes_to_typed_request() {
    let request: RpcRequest =
        serde_json::from_str(include_str!("golden/system.status.request.json"))
            .expect("parse request golden");

    assert_eq!(request.id, RpcId::Number(1));
    assert_eq!(
        request.request,
        Request::SystemStatus(SystemStatusParams {})
    );
}

#[test]
fn golden_response_deserializes_to_typed_response() {
    let response: RpcResponse<StatusInfo> =
        serde_json::from_str(include_str!("golden/system.status.response.json"))
            .expect("parse response golden");

    assert_eq!(response.id, Some(RpcId::Number(1)));
    assert_eq!(response.result, status_info());
}

#[test]
fn golden_error_deserializes_to_typed_error() {
    let response: RpcErrorResponse =
        serde_json::from_str(include_str!("golden/system.status.error.json"))
            .expect("parse error golden");

    assert_eq!(response.id, Some(RpcId::Number(17)));
    let data = response.error.data.expect("error data");
    assert_eq!(data.nexus_code, ErrorCode::PathOutsideRoot);
    assert!(!data.retryable);
}

#[test]
fn index_status_carries_the_end_of_the_last_run() {
    let info = IndexStatusInfo {
        scanning: false,
        folders: 1,
        files: 2,
        last_finished_at: Some(1_700_000_000_000),
    };
    let json = serde_json::to_value(&info).expect("serialize index status");
    assert_eq!(json["last_finished_at"], 1_700_000_000_000_i64);
    let parsed: IndexStatusInfo = serde_json::from_value(json).expect("parse index status");
    assert_eq!(parsed, info);

    let without = IndexStatusInfo {
        last_finished_at: None,
        ..info
    };
    let json = serde_json::to_value(&without).expect("serialize index status");
    assert!(
        json.get("last_finished_at").is_none(),
        "the field is absent while no run has finished"
    );
}

const ROOT_ID: &str = "01900000-0000-7000-8000-000000000001";

fn root_id(text: &str) -> RootId {
    serde_json::from_value(json!(text)).expect("root id")
}

fn root() -> RootDto {
    RootDto {
        root_id: root_id(ROOT_ID),
        kind: RootKind::Native,
        display_name: "Projects".to_owned(),
        path: r"D:\Projects".to_owned(),
        volume_label: Some("Data".to_owned()),
        fs_type: FsType::Ntfs,
        status: RootStatus::Online,
        free_bytes: Some(212_000_000_000),
        total_bytes: Some(500_000_000_000),
        ai_cloud_allowed: false,
        created_at: 1_764_832_800_000,
    }
}

/// Checks request, response and error of one method in both directions.
fn check_method(request: Request, response: Response, error: NexusError, golden: [&str; 3]) {
    let request = RpcRequest {
        jsonrpc: JsonRpcVersion::V2,
        id: RpcId::Number(1),
        request,
    };
    assert_matches_golden(&request, golden[0]);
    let parsed: RpcRequest = serde_json::from_str(golden[0]).expect("parse request golden");
    assert_eq!(parsed, request);

    let tagged = serde_json::to_value(&response).expect("serialize response");
    let result = response.clone().into_result().expect("serialize result");
    let envelope = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::Number(1)),
        result: result.clone(),
    };
    assert_matches_golden(&envelope, golden[1]);
    let parsed: Response =
        serde_json::from_value(json!({ "method": tagged["method"], "result": result }))
            .expect("parse response golden");
    assert_eq!(parsed, response);

    let error = RpcErrorResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::Number(1)),
        error: RpcError::from(error),
    };
    assert_matches_golden(&error, golden[2]);
}

macro_rules! golden {
    ($method:literal) => {
        [
            include_str!(concat!("golden/", $method, ".request.json")),
            include_str!(concat!("golden/", $method, ".response.json")),
            include_str!(concat!("golden/", $method, ".error.json")),
        ]
    };
}

#[test]
fn roots_list_matches_golden() {
    let offline = RootDto {
        root_id: root_id("01900000-0000-7000-8000-000000000002"),
        kind: RootKind::Managed,
        display_name: "USB".to_owned(),
        path: r"F:\Backup".to_owned(),
        volume_label: None,
        fs_type: FsType::ExFat,
        status: RootStatus::Offline,
        free_bytes: None,
        total_bytes: None,
        ai_cloud_allowed: false,
        created_at: 1_764_832_900_000,
    };
    check_method(
        Request::RootsList(RootsListParams {}),
        Response::RootsList(RootsListResult {
            roots: vec![root(), offline],
        }),
        NexusError::new(ErrorCode::InvalidArgument, "Unknown parameter"),
        golden!("roots.list"),
    );
}

#[test]
fn roots_add_matches_golden() {
    check_method(
        Request::RootsAdd(RootsAddParams {
            path: r"D:\Projects".to_owned(),
            display_name: Some("Projects".to_owned()),
        }),
        Response::RootsAdd(root()),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The folder overlaps with an existing storage root",
        )
        .with_details(json!({
            "reason": "overlaps_root",
            "root_id": ROOT_ID,
            "path": r"D:\Projects",
        })),
        golden!("roots.add"),
    );
}

#[test]
fn roots_create_managed_matches_golden() {
    let mut managed = root();
    managed.kind = RootKind::Managed;
    managed.display_name = "NEXUS".to_owned();
    managed.path = r"D:\NEXUS".to_owned();
    check_method(
        Request::RootsCreateManaged(RootsCreateManagedParams {
            path: Some(r"D:\NEXUS".to_owned()),
            display_name: None,
        }),
        Response::RootsCreateManaged(managed),
        NexusError::new(
            ErrorCode::AlreadyExists,
            "The folder already exists and is not empty",
        )
        .with_details(json!({ "reason": "not_empty", "path": r"D:\NEXUS" })),
        golden!("roots.create_managed"),
    );
}

#[test]
fn roots_add_works_without_a_display_name() {
    let request: Request =
        serde_json::from_str(r#"{"method":"roots.add","params":{"path":"D:\\Projects"}}"#)
            .expect("parse request");
    let Request::RootsAdd(params) = request else {
        panic!("wrong method: {request:?}");
    };
    assert_eq!(params.display_name, None);
}

#[test]
fn roots_update_matches_golden() {
    check_method(
        Request::RootsUpdate(RootsUpdateParams {
            root_id: root_id(ROOT_ID),
            display_name: "Projects".to_owned(),
            ai_cloud_allowed: None,
        }),
        Response::RootsUpdate(root()),
        NexusError::new(ErrorCode::NotFound, "The storage root does not exist"),
        golden!("roots.update"),
    );
}

#[test]
fn roots_remove_matches_golden() {
    check_method(
        Request::RootsRemove(RootsRemoveParams {
            root_id: root_id(ROOT_ID),
        }),
        Response::RootsRemove(RootsRemoveResult {
            root_id: root_id(ROOT_ID),
        }),
        NexusError::new(ErrorCode::PermissionDenied, "Only the user may do this"),
        golden!("roots.remove"),
    );
}

#[test]
fn volumes_list_matches_golden() {
    check_method(
        Request::VolumesList(VolumesListParams {}),
        Response::VolumesList(VolumesListResult {
            volumes: vec![VolumeDto {
                volume_id: r"\\?\Volume{00000000-0000-0000-0000-000000000001}\".to_owned(),
                label: Some("Data".to_owned()),
                fs_type: FsType::Ntfs,
                mount_points: vec![r"D:\".to_owned()],
                is_removable: false,
                total_bytes: 500_000_000_000,
                free_bytes: 212_000_000_000,
            }],
        }),
        NexusError::new(ErrorCode::PermissionDenied, "Only the user may do this"),
        golden!("volumes.list"),
    );
}

#[test]
fn unknown_parameters_are_rejected_for_every_method() {
    for request in [
        json!({ "method": "session.hello", "params": { "protocol_version": "1.0", "client": { "kind": "desktop", "name": "a", "version": "1" }, "x": 1 } }),
        json!({ "method": "roots.list", "params": { "x": 1 } }),
        json!({ "method": "roots.add", "params": { "path": "C:\\a", "x": 1 } }),
        json!({ "method": "roots.create_managed", "params": { "path": "C:\\a", "x": 1 } }),
        json!({ "method": "roots.update", "params": { "root_id": ROOT_ID, "display_name": "a", "x": 1 } }),
        json!({ "method": "roots.remove", "params": { "root_id": ROOT_ID, "x": 1 } }),
        json!({ "method": "volumes.list", "params": { "x": 1 } }),
        json!({ "method": "projects.get_context", "params": { "project_id": project_id(), "x": 1 } }),
    ] {
        let result = serde_json::from_value::<Request>(request.clone());
        assert!(result.is_err(), "{request}");
    }
}

#[test]
fn files_edit_requires_expected_hash() {
    let without_hash = json!({
        "method": "files.edit",
        "params": {
            "target": file_target(),
            "edits": [{ "old_text": "alpha", "new_text": "omega" }]
        }
    });
    assert!(serde_json::from_value::<Request>(without_hash).is_err());
}

const EMPTY_HASH: &str = "blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

fn file() -> FileEntryDto {
    FileEntryDto {
        name: "Übersicht.txt".to_owned(),
        rel_path: r"docs\Übersicht.txt".to_owned(),
        uid: None,
        kind: FileKind::File,
        size: Some(12),
        created_at: 1_764_832_800_000,
        modified_at: 1_764_832_900_000,
        hidden: false,
        read_only: true,
        tags: Vec::new(),
        color: None,
    }
}

fn file_target() -> PathRef {
    PathRef::Root {
        root_id: root_id(ROOT_ID),
        rel_path: r"docs\Übersicht.txt".to_owned(),
    }
}

#[test]
fn files_list_matches_golden() {
    let folder = FileEntryDto {
        name: "img".to_owned(),
        rel_path: r"docs\img".to_owned(),
        kind: FileKind::Folder,
        size: None,
        hidden: true,
        read_only: false,
        ..file()
    };
    check_method(
        Request::FilesList(FilesListParams {
            root_id: root_id(ROOT_ID),
            rel_path: "docs".to_owned(),
            sort: FileSort::Size,
            order: SortOrder::Desc,
            filter: FileFilter {
                kind: None,
                ext: vec!["txt".to_owned()],
            },
            limit: Some(2),
            cursor: Some("b3BhcXVl".to_owned()),
        }),
        Response::FilesList(FilesListResult {
            items: vec![folder, file()],
            next_cursor: Some("b3BhcXVl".to_owned()),
            folders: 1,
            files: 5,
            skipped: 0,
            index_fresh_at: None,
        }),
        NexusError::new(
            ErrorCode::RootOffline,
            "The drive of the storage root is not available",
        ),
        golden!("files.list"),
    );
}

#[test]
fn files_get_metadata_matches_golden() {
    let path = r"D:\Projects\docs\Übersicht.txt".to_owned();
    check_method(
        Request::FilesGetMetadata(FilesGetMetadataParams {
            target: PathRef::Path { path: path.clone() },
            include_hash: true,
        }),
        Response::FilesGetMetadata(FileMetadataDto {
            root_id: root_id(ROOT_ID),
            path,
            entry: file(),
            link_count: 1,
            content_hash: Some(EMPTY_HASH.to_owned()),
        }),
        NexusError::new(ErrorCode::NotFound, "not found"),
        golden!("files.get_metadata"),
    );
}

#[test]
fn files_read_matches_golden() {
    check_method(
        Request::FilesRead(FilesReadParams {
            target: file_target(),
            offset: 0,
            max_bytes: Some(4096),
            encoding: ReadEncoding::Auto,
        }),
        Response::FilesRead(FilesReadResult {
            content: String::new(),
            encoding: ContentEncoding::Utf8,
            next_offset: 0,
            total_size: 0,
            truncated: false,
            hash: Some(EMPTY_HASH.to_owned()),
        }),
        NexusError::new(ErrorCode::BinaryContent, "The file is not a text file"),
        golden!("files.read"),
    );
}

#[test]
fn files_open_external_matches_golden() {
    check_method(
        Request::FilesOpenExternal(FilesOpenExternalParams {
            target: file_target(),
        }),
        Response::FilesOpenExternal(FilesOpenExternalResult {}),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "files of this type are not opened",
        )
        .with_details(json!({ "reason": "blocked_type" })),
        golden!("files.open_external"),
    );
}

fn operation_id() -> OperationId {
    serde_json::from_value(json!("01900000-0000-7000-8000-0000000000dd")).expect("operation id")
}

fn operation(
    status: OperationStatusDto,
    summary: &str,
    action: OperationActionDto,
    item_status: OperationItemStatusDto,
) -> OperationResultDto {
    OperationResultDto {
        op_id: operation_id(),
        status,
        summary: summary.to_owned(),
        items: vec![OperationItemDto {
            seq: 0,
            action,
            status: item_status,
            error_code: None,
        }],
        approval_id: None,
        approval_required: None,
        error_code: None,
    }
}

#[test]
fn files_create_matches_golden() {
    check_method(
        Request::FilesCreate(FilesCreateParams {
            reason: None,
            target: PathRef::Root {
                root_id: root_id(ROOT_ID),
                rel_path: r"docs\neu.txt".to_owned(),
            },
            kind: CreateKind::File,
            content: Some("hello".to_owned()),
            conflict: ConflictPolicy::Rename,
            confirm_no_snapshot: false,
            dry_run: true,
        }),
        Response::FilesCreate(operation(
            OperationStatusDto::Previewed,
            r"Create file docs\neu.txt",
            OperationActionDto::Create,
            OperationItemStatusDto::Pending,
        )),
        NexusError::new(ErrorCode::AlreadyExists, "The target already exists"),
        golden!("files.create"),
    );
}

#[test]
fn files_edit_matches_golden() {
    check_method(
        Request::FilesEdit(FilesEditParams {
            reason: None,
            target: file_target(),
            expected_hash: EMPTY_HASH.to_owned(),
            edits: vec![TextEdit {
                old_text: "alpha".to_owned(),
                new_text: "omega".to_owned(),
            }],
            replace_all: None,
            confirm_no_snapshot: false,
            dry_run: false,
        }),
        Response::FilesEdit(operation(
            OperationStatusDto::Succeeded,
            r"Edit docs\Übersicht.txt",
            OperationActionDto::Write,
            OperationItemStatusDto::Done,
        )),
        NexusError::new(ErrorCode::Conflict, "The file changed since it was read"),
        golden!("files.edit"),
    );
}

#[test]
fn files_rename_matches_golden() {
    check_method(
        Request::FilesRename(FilesRenameParams {
            reason: None,
            target: file_target(),
            new_name: "Neu.txt".to_owned(),
            dry_run: false,
        }),
        Response::FilesRename(operation(
            OperationStatusDto::Succeeded,
            r"Rename docs\Übersicht.txt to Neu.txt",
            OperationActionDto::Rename,
            OperationItemStatusDto::Done,
        )),
        NexusError::new(ErrorCode::AlreadyExists, "The target already exists"),
        golden!("files.rename"),
    );
}

#[test]
fn files_move_matches_golden() {
    check_method(
        Request::FilesMove(FilesMoveParams {
            reason: None,
            targets: vec![file_target()],
            target_dir: folder_target(),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }),
        Response::FilesMove(operation(
            OperationStatusDto::Succeeded,
            r"Move 1 entry to docs",
            OperationActionDto::Move,
            OperationItemStatusDto::Done,
        )),
        NexusError::new(ErrorCode::NotFound, "The target does not exist"),
        golden!("files.move"),
    );
}

#[test]
fn files_copy_matches_golden() {
    check_method(
        Request::FilesCopy(FilesCopyParams {
            reason: None,
            targets: vec![file_target()],
            target_dir: folder_target(),
            conflict: ConflictPolicy::Rename,
            confirm_no_snapshot: false,
            dry_run: false,
        }),
        Response::FilesCopy(operation(
            OperationStatusDto::Succeeded,
            r"Copy 1 entry to docs",
            OperationActionDto::Copy,
            OperationItemStatusDto::Done,
        )),
        NexusError::new(ErrorCode::AlreadyExists, "The target already exists"),
        golden!("files.copy"),
    );
}

#[test]
fn files_delete_matches_golden() {
    check_method(
        Request::FilesDelete(FilesDeleteParams {
            targets: vec![file_target()],
            dry_run: false,
        }),
        Response::FilesDelete(operation(
            OperationStatusDto::Succeeded,
            "Delete 1 entry",
            OperationActionDto::Recycle,
            OperationItemStatusDto::Done,
        )),
        NexusError::new(ErrorCode::NotSupported, "The volume has no recycle bin")
            .with_details(json!({ "reason": "no_recycle_bin" })),
        golden!("files.delete"),
    );
}

fn operation_summary() -> OperationSummaryDto {
    OperationSummaryDto {
        op_id: operation_id(),
        kind: OperationKindDto::Edit,
        status: OperationStatusDto::Succeeded,
        principal: "user:desktop".to_owned(),
        root_id: Some(root_id(ROOT_ID)),
        summary: r"Edit docs\Übersicht.txt".to_owned(),
        created_at: 1_764_832_800_000,
        started_at: Some(1_764_832_800_010),
        finished_at: Some(1_764_832_800_020),
        error_code: None,
        undo_of: None,
        undone_by: None,
    }
}

#[test]
fn ops_history_matches_golden() {
    check_method(
        Request::OpsHistory(OpsHistoryParams {
            principal: Some("user:desktop".to_owned()),
            status: Some(OperationStatusDto::Succeeded),
            created_after: Some(1_764_832_800_000),
            created_before: Some(1_764_832_900_000),
            limit: Some(2),
            cursor: Some("b3BhcXVl".to_owned()),
        }),
        Response::OpsHistory(OpsHistoryResult {
            operations: vec![operation_summary()],
            next_cursor: Some("b3BhcXVl".to_owned()),
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The limit must be between 1 and 1000",
        ),
        golden!("ops.history"),
    );
}

#[test]
fn ops_get_matches_golden() {
    check_method(
        Request::OpsGet(OpsGetParams {
            op_id: operation_id(),
        }),
        Response::OpsGet(OpsGetResult {
            operation: OperationDetailDto {
                operation: operation_summary(),
                items: vec![OperationItemDetailDto {
                    seq: 0,
                    action: OperationActionDto::Write,
                    status: OperationItemStatusDto::Done,
                    entry_uid: None,
                    src_path: Some(r"D:\Projects\docs\Übersicht.txt".to_owned()),
                    dst_path: Some(r"D:\Projects\docs\Übersicht.txt".to_owned()),
                    error_code: None,
                    snapshot_id: Some("01900000-0000-7000-8000-0000000000dd-0".to_owned()),
                }],
            },
        }),
        NexusError::new(ErrorCode::NotFound, "The operation does not exist"),
        golden!("ops.get"),
    );
}

#[test]
fn ops_undo_matches_golden() {
    check_method(
        Request::OpsUndo(OpsUndoParams {
            reason: None,
            op_id: operation_id(),
            dry_run: false,
        }),
        Response::OpsUndo(operation(
            OperationStatusDto::Succeeded,
            r"Undo Edit docs\Übersicht.txt",
            OperationActionDto::Write,
            OperationItemStatusDto::Done,
        )),
        NexusError::new(
            ErrorCode::UndoNotPossible,
            "The operation cannot be undone in its current state",
        )
        .with_details(json!({ "reason": "changed_since" })),
        golden!("ops.undo"),
    );
}

fn project_id() -> String {
    "01900000-0000-7000-8000-0000000000ff".to_owned()
}

fn project_file() -> ProjectFileDto {
    ProjectFileDto {
        entry_uid: file_id("01900000-0000-7000-8000-0000000000cc"),
        root_id: root_id(ROOT_ID),
        rel_path: r"docs\übersicht.txt".to_owned(),
        name: "übersicht.txt".to_owned(),
        kind: FileKind::File,
        role: ProjectRole::Member,
        added_at: 1_764_832_800_000,
    }
}

fn project() -> ProjectDto {
    ProjectDto {
        project_id: project_id(),
        name: "Research".to_owned(),
        description: Some("Notes about the project".to_owned()),
        ai_context: Some("Prefer short summaries".to_owned()),
        primary_root_id: Some(root_id(ROOT_ID)),
        created_at: 1_764_832_800_000,
        updated_at: 1_764_832_900_000,
        files: vec![project_file()],
    }
}

#[test]
fn projects_list_matches_golden() {
    check_method(
        Request::ProjectsList(ProjectsListParams {}),
        Response::ProjectsList(ProjectsListResult {
            projects: vec![project()],
        }),
        NexusError::new(ErrorCode::PermissionDenied, "Only the user may do this"),
        golden!("projects.list"),
    );
}

#[test]
fn projects_get_context_matches_golden() {
    check_method(
        Request::ProjectsGetContext(ProjectsGetContextParams {
            project_id: project_id(),
            limit: Some(50),
            cursor: Some("b3BhcXVl".to_owned()),
        }),
        Response::ProjectsGetContext(ProjectsGetContextResult {
            project_id: project_id(),
            name: "Research".to_owned(),
            description: Some("Notes about the project".to_owned()),
            ai_context: Some("Prefer short summaries".to_owned()),
            primary_root_id: Some(root_id(ROOT_ID)),
            key_files: vec![FileMetadataDto {
                root_id: root_id(ROOT_ID),
                path: r"D:\Projects\docs\Übersicht.txt".to_owned(),
                entry: file(),
                link_count: 1,
                content_hash: None,
            }],
            files: vec![project_file()],
            next_cursor: Some("b3BhcXVl".to_owned()),
            total: 3,
        }),
        NexusError::new(ErrorCode::NotFound, "The project does not exist")
            .with_details(json!({ "reason": "unknown_project" })),
        golden!("projects.get_context"),
    );
}

#[test]
fn projects_create_matches_golden() {
    check_method(
        Request::ProjectsCreate(ProjectsCreateParams {
            name: "Research".to_owned(),
            description: Some("Notes about the project".to_owned()),
            ai_context: Some("Prefer short summaries".to_owned()),
            primary_root_id: Some(root_id(ROOT_ID)),
        }),
        Response::ProjectsCreate(ProjectsCreateResult { project: project() }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "A project with this name exists",
        )
        .with_details(json!({ "reason": "duplicate_name" })),
        golden!("projects.create"),
    );
}

#[test]
fn projects_update_matches_golden() {
    check_method(
        Request::ProjectsUpdate(ProjectsUpdateParams {
            project_id: project_id(),
            name: Some("Studies".to_owned()),
            description: Some(String::new()),
            ai_context: None,
        }),
        Response::ProjectsUpdate(ProjectsUpdateResult { project: project() }),
        NexusError::new(ErrorCode::NotFound, "The project does not exist")
            .with_details(json!({ "reason": "unknown_project" })),
        golden!("projects.update"),
    );
}

#[test]
fn projects_add_files_matches_golden() {
    check_method(
        Request::ProjectsAddFiles(ProjectsAddFilesParams {
            project_id: project_id(),
            targets: vec![file_target()],
            role: ProjectRole::Member,
        }),
        Response::ProjectsAddFiles(ProjectsAddFilesResult {
            project: project(),
            added: 1,
        }),
        NexusError::new(
            ErrorCode::TooLarge,
            "At most 1000 files can be added or removed at once",
        ),
        golden!("projects.add_files"),
    );
}

#[test]
fn projects_remove_files_matches_golden() {
    check_method(
        Request::ProjectsRemoveFiles(ProjectsRemoveFilesParams {
            project_id: project_id(),
            targets: vec![file_target()],
        }),
        Response::ProjectsRemoveFiles(ProjectsRemoveFilesResult {
            project: project(),
            removed: 1,
        }),
        NexusError::new(ErrorCode::NotFound, "The project does not exist")
            .with_details(json!({ "reason": "unknown_project" })),
        golden!("projects.remove_files"),
    );
}

#[test]
fn settings_get_matches_golden() {
    check_method(
        Request::SettingsGet(SettingsGetParams {
            keys: Some(vec![
                "index.content.enabled".to_owned(),
                "index.content.max_bytes".to_owned(),
                "user.display_name".to_owned(),
            ]),
        }),
        Response::SettingsGet(SettingsGetResult {
            settings: vec![
                SettingDto {
                    key: "index.content.enabled".to_owned(),
                    value: SettingValue::Bool(true),
                },
                SettingDto {
                    key: "index.content.max_bytes".to_owned(),
                    value: SettingValue::Number(2 * 1024 * 1024),
                },
                SettingDto {
                    key: "user.display_name".to_owned(),
                    value: SettingValue::Text("Leon".to_owned()),
                },
            ],
        }),
        NexusError::new(ErrorCode::InvalidArgument, "Unknown setting unknown.key"),
        golden!("settings.get"),
    );
}

#[test]
fn settings_set_matches_golden() {
    check_method(
        Request::SettingsSet(SettingsSetParams {
            key: "user.display_name".to_owned(),
            value: SettingValue::Text("Leon".to_owned()),
        }),
        Response::SettingsSet(SettingsSetResult {
            setting: SettingDto {
                key: "user.display_name".to_owned(),
                value: SettingValue::Text("Leon".to_owned()),
            },
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The value does not fit the setting user.display_name",
        ),
        golden!("settings.set"),
    );
}

#[test]
fn settings_get_without_keys_reads_every_setting() {
    let request = json!({ "method": "settings.get", "params": {} });
    let Request::SettingsGet(params) = serde_json::from_value(request).expect("parse request")
    else {
        panic!("wrong method");
    };
    assert_eq!(params.keys, None);
}

#[test]
fn files_list_has_defaults() {
    let request = json!({ "method": "files.list", "params": { "root_id": ROOT_ID } });
    let Request::FilesList(params) = serde_json::from_value(request).expect("parse request") else {
        panic!("wrong method");
    };
    assert_eq!((params.rel_path.as_str(), params.limit), ("", None));
    assert_eq!(
        (params.sort, params.order),
        (FileSort::Name, SortOrder::Asc)
    );
    assert_eq!(params.filter, FileFilter::default());
}

#[test]
fn path_ref_accepts_exactly_one_variant() {
    for valid in [
        json!({ "file_id": ROOT_ID }),
        json!({ "path": "D:\\a" }),
        json!({ "root_id": ROOT_ID, "rel_path": "" }),
    ] {
        let parsed: PathRef = serde_json::from_value(valid.clone()).expect("valid reference");
        assert_eq!(serde_json::to_value(parsed).expect("serialize"), valid);
    }
    for invalid in [
        json!({}),
        json!({ "root_id": ROOT_ID }),
        json!({ "rel_path": "a" }),
        json!({ "path": "D:\\a", "file_id": ROOT_ID }),
        json!({ "path": "D:\\a", "root_id": ROOT_ID, "rel_path": "a" }),
        json!({ "path": "D:\\a", "x": 1 }),
        json!("D:\\a"),
    ] {
        let result = serde_json::from_value::<PathRef>(invalid.clone());
        assert!(result.is_err(), "{invalid}");
    }
}

fn tag_id() -> String {
    "01900000-0000-7000-8000-0000000000aa".to_owned()
}

fn file_id(text: &str) -> FileId {
    serde_json::from_value(json!(text)).expect("file id")
}

fn tag() -> TagDto {
    TagDto {
        tag_id: tag_id(),
        name: "Work".to_owned(),
        color: Some("#ff0000".to_owned()),
    }
}

fn search_filter() -> SearchFilter {
    SearchFilter {
        kind: Some(FileKind::File),
        ext: vec!["txt".to_owned()],
        modified_after: Some(1_764_832_800_000),
        modified_before: None,
        min_size: None,
        max_size: Some(1_000_000),
        tag_ids: vec![tag_id()],
    }
}

#[test]
fn search_files_matches_golden() {
    check_method(
        Request::SearchFiles(SearchFilesParams {
            query: "Übersicht".to_owned(),
            root_ids: vec![root_id(ROOT_ID)],
            filter: search_filter(),
            sort: SearchSort::Relevance,
            order: SortOrder::Asc,
            limit: Some(2),
            cursor: Some("b3BhcXVl".to_owned()),
        }),
        Response::SearchFiles(SearchResult {
            items: vec![SearchHitDto {
                root_id: root_id(ROOT_ID),
                rel_path: r"docs\Übersicht.txt".to_owned(),
                name: "Übersicht.txt".to_owned(),
                kind: FileKind::File,
                size: Some(42),
                modified_at: 1_764_832_900_000,
                match_type: SearchMatch::Name,
            }],
            next_cursor: Some("b3BhcXVl".to_owned()),
            type_counts: [("txt".to_owned(), 1)].into_iter().collect(),
            type_counts_capped: false,
            total: 1,
            total_capped: false,
            took_ms: 3,
            index_fresh_at: Some(1_764_832_950_000),
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The limit must be between 1 and 1000",
        ),
        golden!("search.files"),
    );
}

#[test]
fn search_content_matches_golden() {
    check_method(
        Request::SearchContent(SearchContentParams {
            query: "\"genaue Wortgruppe\" wort*".to_owned(),
            root_ids: vec![root_id(ROOT_ID)],
            filter: SearchFilter {
                kind: Some(FileKind::File),
                ext: vec!["md".to_owned()],
                ..SearchFilter::default()
            },
            limit: Some(5),
            cursor: None,
        }),
        Response::SearchContent(SearchResult {
            items: vec![SearchHitDto {
                root_id: root_id(ROOT_ID),
                rel_path: r"docs\notizen.md".to_owned(),
                name: "notizen.md".to_owned(),
                kind: FileKind::File,
                size: Some(2048),
                modified_at: 1_764_832_900_000,
                match_type: SearchMatch::Content,
            }],
            next_cursor: None,
            type_counts: [("md".to_owned(), 1)].into_iter().collect(),
            type_counts_capped: false,
            total: 1,
            total_capped: false,
            took_ms: 7,
            index_fresh_at: Some(1_764_832_950_000),
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The query must not be empty unless tags are given",
        ),
        golden!("search.content"),
    );
}

#[test]
fn tags_list_matches_golden() {
    check_method(
        Request::TagsList(TagsListParams {}),
        Response::TagsList(TagsListResult { tags: vec![tag()] }),
        NexusError::new(ErrorCode::PermissionDenied, "Only the user may do this"),
        golden!("tags.list"),
    );
}

#[test]
fn tags_create_matches_golden() {
    check_method(
        Request::TagsCreate(TagsCreateParams {
            name: "Work".to_owned(),
            color: Some("#ff0000".to_owned()),
        }),
        Response::TagsCreate(TagsCreateResult { tag: tag() }),
        NexusError::new(ErrorCode::InvalidArgument, "A tag with this name exists")
            .with_details(json!({ "reason": "duplicate_name" })),
        golden!("tags.create"),
    );
}

#[test]
fn tags_update_matches_golden() {
    check_method(
        Request::TagsUpdate(TagsUpdateParams {
            tag_id: tag_id(),
            name: Some("Job".to_owned()),
            color: Some(String::new()),
        }),
        Response::TagsUpdate(TagsUpdateResult {
            tag: TagDto {
                tag_id: tag_id(),
                name: "Job".to_owned(),
                color: None,
            },
        }),
        NexusError::new(ErrorCode::NotFound, "The tag does not exist")
            .with_details(json!({ "reason": "unknown_tag" })),
        golden!("tags.update"),
    );
}

#[test]
fn tags_delete_matches_golden() {
    check_method(
        Request::TagsDelete(TagsDeleteParams { tag_id: tag_id() }),
        Response::TagsDelete(TagsDeleteResult { tag_id: tag_id() }),
        NexusError::new(ErrorCode::NotFound, "The tag does not exist")
            .with_details(json!({ "reason": "unknown_tag" })),
        golden!("tags.delete"),
    );
}

#[test]
fn tags_assign_matches_golden() {
    check_method(
        Request::TagsAssign(TagsAssignParams {
            tag_id: tag_id(),
            targets: vec![PathRef::Root {
                root_id: root_id(ROOT_ID),
                rel_path: r"docs\Übersicht.txt".to_owned(),
            }],
        }),
        Response::TagsAssign(TagsAssignResult {
            tag_id: tag_id(),
            assigned: 2,
        }),
        NexusError::new(ErrorCode::NotFound, "The entry is not in the index")
            .with_details(json!({ "reason": "not_indexed" })),
        golden!("tags.assign"),
    );
}

#[test]
fn tags_unassign_matches_golden() {
    check_method(
        Request::TagsUnassign(TagsUnassignParams {
            tag_id: tag_id(),
            targets: vec![PathRef::Root {
                root_id: root_id(ROOT_ID),
                rel_path: r"docs\Übersicht.txt".to_owned(),
            }],
        }),
        Response::TagsUnassign(TagsUnassignResult {
            tag_id: tag_id(),
            removed: 1,
        }),
        NexusError::new(ErrorCode::NotFound, "The tag does not exist")
            .with_details(json!({ "reason": "unknown_tag" })),
        golden!("tags.unassign"),
    );
}

fn folder_target() -> PathRef {
    PathRef::Root {
        root_id: root_id(ROOT_ID),
        rel_path: "docs".to_owned(),
    }
}

fn pinned(placement: PinPlacement) -> PinnedEntryDto {
    PinnedEntryDto {
        root_id: root_id(ROOT_ID),
        rel_path: "docs".to_owned(),
        name: "docs".to_owned(),
        kind: FileKind::Folder,
        placement,
    }
}

#[test]
fn ui_appearance_set_matches_golden() {
    check_method(
        Request::UiAppearanceSet(UiAppearanceSetParams {
            target: folder_target(),
            color: UiColor::Red,
        }),
        Response::UiAppearanceSet(UiAppearanceSetResult {
            color: UiColor::Red,
        }),
        NexusError::new(ErrorCode::NotFound, "The entry is not in the index")
            .with_details(json!({ "reason": "not_indexed" })),
        golden!("ui.appearance.set"),
    );
}

#[test]
fn ui_pins_list_matches_golden() {
    check_method(
        Request::UiPinsList(UiPinsListParams {}),
        Response::UiPinsList(UiPinsListResult {
            pins: vec![pinned(PinPlacement::Both)],
        }),
        NexusError::new(ErrorCode::PermissionDenied, "Only the user may do this"),
        golden!("ui.pins.list"),
    );
}

#[test]
fn ui_pins_add_matches_golden() {
    check_method(
        Request::UiPinsAdd(UiPinsAddParams {
            target: folder_target(),
            placement: PinPlacement::Home,
        }),
        Response::UiPinsAdd(UiPinsAddResult {
            pin: pinned(PinPlacement::Home),
        }),
        NexusError::new(ErrorCode::NotFound, "The entry is not in the index")
            .with_details(json!({ "reason": "not_indexed" })),
        golden!("ui.pins.add"),
    );
}

#[test]
fn ui_pins_remove_matches_golden() {
    check_method(
        Request::UiPinsRemove(UiPinsRemoveParams {
            target: folder_target(),
        }),
        Response::UiPinsRemove(UiPinsRemoveResult { removed: true }),
        NexusError::new(ErrorCode::NotFound, "The entry is not in the index")
            .with_details(json!({ "reason": "not_indexed" })),
        golden!("ui.pins.remove"),
    );
}

#[test]
fn ui_pins_reorder_matches_golden() {
    check_method(
        Request::UiPinsReorder(UiPinsReorderParams {
            entry_ids: vec![
                file_id("01900000-0000-7000-8000-0000000000cc"),
                file_id("01900000-0000-7000-8000-0000000000bb"),
            ],
        }),
        Response::UiPinsReorder(UiPinsReorderResult {
            pins: vec![pinned(PinPlacement::Both)],
        }),
        NexusError::new(ErrorCode::PermissionDenied, "Only the user may do this"),
        golden!("ui.pins.reorder"),
    );
}

#[test]
fn ui_recent_list_matches_golden() {
    check_method(
        Request::UiRecentList(UiRecentListParams { limit: Some(5) }),
        Response::UiRecentList(UiRecentListResult {
            entries: vec![RecentEntryDto {
                root_id: root_id(ROOT_ID),
                rel_path: "docs".to_owned(),
                name: "docs".to_owned(),
                kind: FileKind::Folder,
                opened_at: 1_764_832_950_000,
                open_count: 2,
            }],
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The limit must be between 1 and 200",
        ),
        golden!("ui.recent.list"),
    );
}

#[test]
fn ui_recent_touch_matches_golden() {
    check_method(
        Request::UiRecentTouch(UiRecentTouchParams {
            target: folder_target(),
        }),
        Response::UiRecentTouch(UiRecentTouchResult {
            opened_at: 1_764_832_950_000,
        }),
        NexusError::new(ErrorCode::NotFound, "The entry is not in the index")
            .with_details(json!({ "reason": "not_indexed" })),
        golden!("ui.recent.touch"),
    );
}

fn profile() -> AgentProfileDto {
    AgentProfileDto {
        profile_id: "coding-agent".to_owned(),
        display_name: "Coding agent".to_owned(),
        enabled: true,
        rate_limit_per_min: 120,
        max_read_bytes: 1_048_576,
        created_at: 1_764_832_800_000,
        updated_at: 1_764_832_900_000,
    }
}

fn unknown_profile() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The agent profile does not exist")
        .with_details(json!({ "reason": "unknown_profile" }))
}

fn desktop_only_error() -> NexusError {
    NexusError::new(
        ErrorCode::PermissionDenied,
        "Only the desktop application may do this",
    )
}

fn grant(permission: PermissionDto, mode: GrantModeDto) -> GrantDto {
    GrantDto {
        profile_id: "coding-agent".to_owned(),
        root_id: root_id(ROOT_ID),
        permission,
        mode,
    }
}

#[test]
fn profiles_list_matches_golden() {
    check_method(
        Request::ProfilesList(ProfilesListParams {}),
        Response::ProfilesList(ProfilesListResult {
            profiles: vec![profile()],
        }),
        desktop_only_error(),
        golden!("profiles.list"),
    );
}

#[test]
fn profiles_create_matches_golden() {
    let created = AgentProfileDto {
        updated_at: 1_764_832_800_000,
        ..profile()
    };
    check_method(
        Request::ProfilesCreate(ProfilesCreateParams {
            profile_id: "coding-agent".to_owned(),
            display_name: "Coding agent".to_owned(),
            enabled: Some(true),
            rate_limit_per_min: Some(120),
            max_read_bytes: Some(1_048_576),
        }),
        Response::ProfilesCreate(ProfilesCreateResult { profile: created }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "A profile with this identifier exists",
        )
        .with_details(json!({ "reason": "duplicate_profile" })),
        golden!("profiles.create"),
    );
}

#[test]
fn profiles_update_matches_golden() {
    let changed = AgentProfileDto {
        display_name: "Coding helper".to_owned(),
        enabled: false,
        rate_limit_per_min: 60,
        max_read_bytes: 4096,
        updated_at: 1_764_833_000_000,
        ..profile()
    };
    check_method(
        Request::ProfilesUpdate(ProfilesUpdateParams {
            profile_id: "coding-agent".to_owned(),
            display_name: Some("Coding helper".to_owned()),
            enabled: Some(false),
            rate_limit_per_min: Some(60),
            max_read_bytes: Some(4096),
        }),
        Response::ProfilesUpdate(ProfilesUpdateResult { profile: changed }),
        unknown_profile(),
        golden!("profiles.update"),
    );
}

#[test]
fn profiles_delete_matches_golden() {
    check_method(
        Request::ProfilesDelete(ProfilesDeleteParams {
            profile_id: "coding-agent".to_owned(),
        }),
        Response::ProfilesDelete(ProfilesDeleteResult {
            profile_id: "coding-agent".to_owned(),
        }),
        unknown_profile(),
        golden!("profiles.delete"),
    );
}

#[test]
fn grants_list_matches_golden() {
    check_method(
        Request::GrantsList(GrantsListParams { profile_id: None }),
        Response::GrantsList(GrantsListResult {
            grants: vec![
                grant(PermissionDto::FilesystemRead, GrantModeDto::Allow),
                grant(PermissionDto::FilesystemSearch, GrantModeDto::Allow),
            ],
        }),
        desktop_only_error(),
        golden!("grants.list"),
    );
}

const APPROVAL_ID: &str = "01900000-0000-7000-8000-0000000000ee";

fn approval_preview() -> ApprovalPreviewDto {
    ApprovalPreviewDto {
        paths: vec![ApprovalPathDto {
            path: r"D:\Projects\docs\Übersicht.txt".to_owned(),
            source_path: None,
            action: OperationActionDto::Write,
            size_before: Some(12),
            size_after: Some(10),
        }],
        sizes: ApprovalSizesDto {
            before_bytes: 12,
            after_bytes: 10,
        },
        stats: ApprovalStatsDto {
            files: 1,
            folders: 0,
            entries: 1,
            added_lines: 1,
            removed_lines: 1,
        },
        diff: Some(ApprovalDiffDto {
            path: r"docs\Übersicht.txt".to_owned(),
            text: "--- a/docs\\Übersicht.txt\n+++ b/docs\\Übersicht.txt\n".to_owned(),
            truncated: false,
            limit_bytes: 65_536,
        }),
        reason: Some(ApprovalReasonDto {
            text: "Fix typo".to_owned(),
            untrusted: true,
            length: 9,
        }),
        claimed_display: Some(ClientDisplayDto {
            provider: "Anthropic".to_owned(),
            model: "Claude".to_owned(),
            locality: "cloud".to_owned(),
        }),
    }
}

fn approval(status: ApprovalStatusDto) -> ApprovalDto {
    let decided = status != ApprovalStatusDto::Pending;
    ApprovalDto {
        approval_id: APPROVAL_ID.to_owned(),
        op_id: operation_id(),
        requested_by: "agent:coding-agent".to_owned(),
        risk: ApprovalRiskDto::Medium,
        preview: approval_preview(),
        status,
        decided_by: decided.then(|| "user:desktop".to_owned()),
        decided_at: decided.then_some(1_764_838_900_000),
        expires_at: 1_764_925_200_000,
        created_at: 1_764_838_800_000,
    }
}

#[test]
fn approvals_list_matches_golden() {
    check_method(
        Request::ApprovalsList(ApprovalsListParams {}),
        Response::ApprovalsList(ApprovalsListResult {
            approvals: vec![approval(ApprovalStatusDto::Pending)],
        }),
        desktop_only_error(),
        golden!("approvals.list"),
    );
}

#[test]
fn audit_list_matches_golden() {
    check_method(
        Request::AuditList(AuditListParams {
            principal: Some("agent:coding-agent".to_owned()),
            event_type: Some(AuditEventTypeDto::ToolCall),
            created_after: Some(1_764_832_800_000),
            created_before: Some(1_764_832_900_000),
            limit: Some(2),
            cursor: Some("b3BhcXVl".to_owned()),
        }),
        Response::AuditList(AuditListResult {
            events: vec![AuditEventDto {
                event_id: 42,
                ts: 1_764_832_850_000,
                principal: "agent:coding-agent".to_owned(),
                event_type: AuditEventTypeDto::ToolCall,
                op_id: Some(operation_id()),
                target: Some("read_file".to_owned()),
                details: Some(json!({
                    "tool": "read_file",
                    "method": "files.read",
                    "params": { "target": "docs" },
                    "result_code": "OK"
                })),
            }],
            next_cursor: Some("b3BhcXVl".to_owned()),
        }),
        desktop_only_error(),
        golden!("audit.list"),
    );
}

#[test]
fn audit_export_matches_golden() {
    check_method(
        Request::AuditExport(AuditExportParams {
            target_dir: r"D:\Exports".to_owned(),
            principal: Some("agent:coding-agent".to_owned()),
            event_type: Some(AuditEventTypeDto::ToolCall),
            created_after: Some(1_764_832_800_000),
            created_before: Some(1_764_832_900_000),
            dry_run: false,
        }),
        Response::AuditExport(AuditExportResult {
            directory: r"D:\Exports".to_owned(),
            file_name: "nexus-audit.jsonl".to_owned(),
            event_count: 1,
            written: true,
        }),
        desktop_only_error(),
        golden!("audit.export"),
    );
}

#[test]
fn diagnostics_report_matches_golden() {
    check_method(
        Request::DiagnosticsReport(DiagnosticsReportParams {
            target_dir: r"D:\Exports".to_owned(),
            dry_run: false,
        }),
        Response::DiagnosticsReport(DiagnosticsReportResult {
            directory: r"D:\Exports".to_owned(),
            folder_name: "nexus-report".to_owned(),
            files: vec![
                "nexus-report/report.json".to_owned(),
                "nexus-report/settings.json".to_owned(),
                "nexus-report/logs/nexusd.log.2026-12-21".to_owned(),
            ],
            version: "0.1.0".to_owned(),
            windows_build: "10.0.22631".to_owned(),
            written: true,
        }),
        desktop_only_error(),
        golden!("diagnostics.report"),
    );
}

#[test]
fn approvals_decide_matches_golden() {
    check_method(
        Request::ApprovalsDecide(ApprovalsDecideParams {
            approval_id: APPROVAL_ID.to_owned(),
            decision: ApprovalDecision::Approve,
            note: Some("Looks good".to_owned()),
        }),
        Response::ApprovalsDecide(Box::new(ApprovalsDecideResult {
            approval: approval(ApprovalStatusDto::Approved),
            operation: operation(
                OperationStatusDto::Succeeded,
                r"Edit docs\Übersicht.txt",
                OperationActionDto::Write,
                OperationItemStatusDto::Done,
            ),
        })),
        NexusError::new(ErrorCode::ApprovalExpired, "The approval has expired")
            .with_details(json!({ "reason": "expired" })),
        golden!("approvals.decide"),
    );
}

#[test]
fn grants_set_matches_golden() {
    check_method(
        Request::GrantsSet(GrantsSetParams {
            profile_id: "coding-agent".to_owned(),
            root_id: root_id(ROOT_ID),
            assign_root: true,
            permission: None,
            mode: None,
        }),
        Response::GrantsSet(GrantsSetResult {
            grants: vec![
                grant(
                    PermissionDto::FilesystemCreate,
                    GrantModeDto::ApprovalRequired,
                ),
                grant(
                    PermissionDto::FilesystemModify,
                    GrantModeDto::ApprovalRequired,
                ),
                grant(
                    PermissionDto::FilesystemMove,
                    GrantModeDto::ApprovalRequired,
                ),
                grant(PermissionDto::FilesystemRead, GrantModeDto::Allow),
                grant(PermissionDto::FilesystemSearch, GrantModeDto::Allow),
            ],
        }),
        unknown_profile(),
        golden!("grants.set"),
    );
}

fn ai_provider() -> AiProviderDto {
    AiProviderDto {
        provider_id: "local-ollama".to_owned(),
        kind: AiProviderKindDto::OpenAiCompatible,
        display_name: "Ollama".to_owned(),
        base_url: "http://127.0.0.1:11434".to_owned(),
        default_model: "llama3".to_owned(),
        locality: AiProviderLocalityDto::Local,
        effective_locality: AiProviderLocalityDto::Local,
        allow_file_content: false,
        enabled: true,
        has_secret: false,
        created_at: 1_764_832_800_000,
        updated_at: 1_764_832_800_000,
    }
}

fn unknown_provider() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The AI provider does not exist")
        .with_details(json!({ "reason": "unknown_provider" }))
}

#[test]
fn ai_providers_list_matches_golden() {
    check_method(
        Request::AiProvidersList(AiProvidersListParams {}),
        Response::AiProvidersList(AiProvidersListResult {
            providers: vec![ai_provider()],
        }),
        desktop_only_error(),
        golden!("ai.providers.list"),
    );
}

#[test]
fn ai_providers_add_matches_golden() {
    check_method(
        Request::AiProvidersAdd(AiProvidersAddParams {
            provider_id: "local-ollama".to_owned(),
            kind: AiProviderKindDto::OpenAiCompatible,
            display_name: "Ollama".to_owned(),
            base_url: "http://127.0.0.1:11434".to_owned(),
            default_model: "llama3".to_owned(),
            locality: AiProviderLocalityDto::Local,
            allow_file_content: Some(false),
            enabled: Some(true),
        }),
        Response::AiProvidersAdd(AiProvidersAddResult {
            provider: ai_provider(),
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "A provider with this identifier exists",
        )
        .with_details(json!({ "reason": "duplicate_provider" })),
        golden!("ai.providers.add"),
    );
}

#[test]
fn ai_providers_update_matches_golden() {
    let changed = AiProviderDto {
        display_name: "Local model".to_owned(),
        default_model: "qwen2.5".to_owned(),
        allow_file_content: true,
        updated_at: 1_764_833_000_000,
        ..ai_provider()
    };
    check_method(
        Request::AiProvidersUpdate(AiProvidersUpdateParams {
            provider_id: "local-ollama".to_owned(),
            kind: Some(AiProviderKindDto::OpenAiCompatible),
            display_name: Some("Local model".to_owned()),
            base_url: Some("http://127.0.0.1:11434".to_owned()),
            default_model: Some("qwen2.5".to_owned()),
            locality: Some(AiProviderLocalityDto::Local),
            allow_file_content: Some(true),
            enabled: Some(true),
        }),
        Response::AiProvidersUpdate(AiProvidersUpdateResult { provider: changed }),
        unknown_provider(),
        golden!("ai.providers.update"),
    );
}

#[test]
fn ai_providers_remove_matches_golden() {
    check_method(
        Request::AiProvidersRemove(AiProvidersRemoveParams {
            provider_id: "local-ollama".to_owned(),
        }),
        Response::AiProvidersRemove(AiProvidersRemoveResult {
            provider_id: "local-ollama".to_owned(),
        }),
        unknown_provider(),
        golden!("ai.providers.remove"),
    );
}

#[test]
fn ai_providers_set_secret_matches_golden() {
    check_method(
        Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: "local-ollama".to_owned(),
            secret: "test-secret-not-real".to_owned(),
        }),
        Response::AiProvidersSetSecret(AiProvidersSetSecretResult {
            provider_id: "local-ollama".to_owned(),
            has_secret: true,
        }),
        unknown_provider(),
        golden!("ai.providers.set_secret"),
    );
}

#[test]
fn ai_providers_test_matches_golden() {
    check_method(
        Request::AiProvidersTest(AiProvidersTestParams {
            provider_id: "local-ollama".to_owned(),
        }),
        Response::AiProvidersTest(AiProvidersTestResult {
            provider_id: "local-ollama".to_owned(),
            ok: true,
            models: vec!["llama3".to_owned(), "qwen2.5".to_owned()],
            duration_ms: 42,
        }),
        unknown_provider(),
        golden!("ai.providers.test"),
    );
}

#[test]
fn ai_prepare_context_matches_golden() {
    check_method(
        Request::AiPrepareContext(AiPrepareContextParams {
            provider_id: "local-ollama".to_owned(),
            files: vec![AiContextFileRef {
                root_id: root_id(ROOT_ID),
                path: r"docs\Übersicht.txt".to_owned(),
            }],
        }),
        Response::AiPrepareContext(AiPrepareContextResult {
            context_id: "01900000-0000-7000-8000-0000000000c0".to_owned(),
            provider: ai_provider(),
            files: vec![AiContextFileDto {
                root_id: root_id(ROOT_ID),
                path: r"docs\Übersicht.txt".to_owned(),
                bytes: 12,
                hash: EMPTY_HASH.to_owned(),
            }],
            skipped: vec![AiSkippedFileDto {
                root_id: root_id(ROOT_ID),
                path: ".env".to_owned(),
                reason: AiContextSkipReason::SensitiveFile,
            }],
            total_bytes: 12,
            effective_locality: AiProviderLocalityDto::Local,
            leaves_device: false,
            missing_keys: vec![AiMissingKey::ProviderAllowFileContent],
        }),
        NexusError::new(
            ErrorCode::CloudTransferDenied,
            "File contents may not be sent to this provider",
        )
        .with_details(json!({ "missing_keys": ["root_ai_cloud_allowed"] })),
        golden!("ai.prepare_context"),
    );
}

#[test]
fn ai_chat_matches_golden() {
    check_method(
        Request::AiChat(AiChatParams {
            request_id: "req-1".to_owned(),
            provider_id: "local-ollama".to_owned(),
            model: "llama3".to_owned(),
            messages: vec![AiChatMessageDto {
                role: "user".to_owned(),
                content: "Summarize the files".to_owned(),
            }],
            context_id: Some("01900000-0000-7000-8000-0000000000c0".to_owned()),
            confirmed: true,
        }),
        Response::AiChat(AiChatResult {
            request_id: "req-1".to_owned(),
        }),
        NexusError::new(
            ErrorCode::Conflict,
            "A file changed since the context preview; prepare a new preview",
        )
        .with_details(json!({ "reason": "context_changed" })),
        golden!("ai.chat"),
    );
}

#[test]
fn ai_cancel_matches_golden() {
    check_method(
        Request::AiCancel(AiCancelParams {
            request_id: "req-1".to_owned(),
        }),
        Response::AiCancel(AiCancelResult {
            request_id: "req-1".to_owned(),
            cancelled: true,
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The request identifier must have 1 to 100 visible characters",
        )
        .with_details(json!({ "reason": "invalid_request_id" })),
        golden!("ai.cancel"),
    );
}
