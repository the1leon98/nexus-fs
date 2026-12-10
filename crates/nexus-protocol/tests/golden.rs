//! Contract tests against the golden files in `tests/golden/` (API.md 9).

use nexus_protocol::{
    ContentEncoding, ErrorCode, FileEntryDto, FileFilter, FileKind, FileMetadataDto, FileSort,
    FilesGetMetadataParams, FilesListParams, FilesListResult, FilesOpenExternalParams,
    FilesOpenExternalResult, FilesReadParams, FilesReadResult, FsType, IndexStatusInfo,
    JsonRpcVersion, NexusError, PathRef, ReadEncoding, Request, Response, RootDto, RootId,
    RootKind, RootStatus, RootsAddParams, RootsListParams, RootsListResult, RootsRemoveParams,
    RootsRemoveResult, RootsUpdateParams, RpcError, RpcErrorResponse, RpcId, RpcRequest,
    RpcResponse, SettingDto, SettingValue, SettingsGetParams, SettingsGetResult, SettingsSetParams,
    SettingsSetResult, SortOrder, StatusInfo, SystemStatusParams, VolumeDto, VolumesListParams,
    VolumesListResult,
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
    }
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
        json!({ "method": "roots.list", "params": { "x": 1 } }),
        json!({ "method": "roots.add", "params": { "path": "C:\\a", "x": 1 } }),
        json!({ "method": "roots.update", "params": { "root_id": ROOT_ID, "display_name": "a", "x": 1 } }),
        json!({ "method": "roots.remove", "params": { "root_id": ROOT_ID, "x": 1 } }),
        json!({ "method": "volumes.list", "params": { "x": 1 } }),
    ] {
        let result = serde_json::from_value::<Request>(request.clone());
        assert!(result.is_err(), "{request}");
    }
}

const EMPTY_HASH: &str = "blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

fn file() -> FileEntryDto {
    FileEntryDto {
        name: "Übersicht.txt".to_owned(),
        rel_path: r"docs\Übersicht.txt".to_owned(),
        kind: FileKind::File,
        size: Some(12),
        created_at: 1_764_832_800_000,
        modified_at: 1_764_832_900_000,
        hidden: false,
        read_only: true,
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

#[test]
fn settings_get_matches_golden() {
    check_method(
        Request::SettingsGet(SettingsGetParams {
            keys: Some(vec![
                "index.content.enabled".to_owned(),
                "index.content.max_bytes".to_owned(),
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
            key: "index.content.enabled".to_owned(),
            value: SettingValue::Bool(false),
        }),
        Response::SettingsSet(SettingsSetResult {
            setting: SettingDto {
                key: "index.content.enabled".to_owned(),
                value: SettingValue::Bool(false),
            },
        }),
        NexusError::new(
            ErrorCode::InvalidArgument,
            "The value does not fit the setting index.content.max_bytes",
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
