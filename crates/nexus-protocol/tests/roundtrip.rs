//! Serialization round-trip and negative tests for the protocol types.

use std::collections::HashSet;
use std::fmt::Debug;

use nexus_protocol::{
    ErrorCode, FileId, JsonRpcVersion, NEXUS_ERROR_CODE, NexusError, NexusErrorData, OperationId,
    Request, Response, RootId, RpcError, RpcErrorResponse, RpcId, RpcRequest, RpcResponse,
    SessionId, StatusInfo, SystemStatusParams, all_schemas,
};
use proptest::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use uuid::Uuid;

fn roundtrip<T>(value: &T) -> Value
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    let encoded = serde_json::to_value(value).expect("serialize value");
    let decoded: T = serde_json::from_value(encoded.clone()).expect("deserialize value");
    assert_eq!(&decoded, value);
    encoded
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
fn request_roundtrip() {
    let request = Request::SystemStatus(SystemStatusParams {});
    let encoded = roundtrip(&request);
    assert_eq!(encoded, json!({ "method": "system.status", "params": {} }));
}

#[test]
fn response_roundtrip() {
    let response = Response::SystemStatus(status_info());
    let encoded = roundtrip(&response);
    assert_eq!(encoded["method"], json!("system.status"));
    assert_eq!(
        encoded["result"],
        serde_json::to_value(status_info()).expect("status")
    );
}

#[test]
fn status_info_roundtrip() {
    roundtrip(&status_info());
}

#[test]
fn params_and_version_roundtrip() {
    roundtrip(&SystemStatusParams {});
    roundtrip(&JsonRpcVersion::V2);
}

#[test]
fn json_rpc_envelope_roundtrip() {
    let request = RpcRequest {
        jsonrpc: JsonRpcVersion::V2,
        id: RpcId::Number(1),
        request: Request::SystemStatus(SystemStatusParams {}),
    };
    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::Number(1)),
        result: status_info(),
    };
    let error = NexusError::new(
        ErrorCode::PathOutsideRoot,
        "Path is outside of allowed roots",
    )
    .with_details(json!({ "path": "C:\\Windows" }));
    let error_response = RpcErrorResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::Number(17)),
        error: RpcError::from(error.clone()),
    };

    roundtrip(&request);
    roundtrip(&response);
    roundtrip(&error);
    roundtrip(&NexusErrorData::from(&error));
    roundtrip(&RpcError::from(error));
    roundtrip(&error_response);
}

#[test]
fn rpc_ids_roundtrip_as_number_and_string() {
    roundtrip(&RpcId::Number(42));
    roundtrip(&RpcId::String("request-42".to_owned()));

    let request = RpcRequest {
        jsonrpc: JsonRpcVersion::V2,
        id: RpcId::String("request-42".to_owned()),
        request: Request::SystemStatus(SystemStatusParams {}),
    };
    let encoded = roundtrip(&request);
    assert_eq!(encoded["id"], json!("request-42"));
}

#[test]
fn rpc_response_null_id_serializes_as_null() {
    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: None,
        result: status_info(),
    };

    let encoded = roundtrip(&response);
    assert_eq!(encoded["id"], Value::Null);
    assert!(encoded.get("method").is_none());
    assert!(encoded.get("result").is_some());
}

#[test]
fn rpc_success_response_has_no_method_member() {
    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: Some(RpcId::String("request-42".to_owned())),
        result: status_info(),
    };

    let encoded = roundtrip(&response);
    assert!(encoded.get("method").is_none());
    assert_eq!(encoded["id"], json!("request-42"));
    assert_eq!(
        encoded["result"],
        serde_json::to_value(status_info()).expect("status")
    );
}

#[test]
fn error_retryability_follows_api_table() {
    let retryable = [
        ErrorCode::RateLimited,
        ErrorCode::Locked,
        ErrorCode::RootOffline,
        ErrorCode::IoError,
        ErrorCode::ProviderError,
        ErrorCode::ShuttingDown,
    ];
    let all_codes = [
        ErrorCode::InvalidArgument,
        ErrorCode::UnsupportedVersion,
        ErrorCode::NotFound,
        ErrorCode::AlreadyExists,
        ErrorCode::Conflict,
        ErrorCode::PathInvalid,
        ErrorCode::PathOutsideRoot,
        ErrorCode::ReparsePointDenied,
        ErrorCode::PermissionDenied,
        ErrorCode::ApprovalRequired,
        ErrorCode::ApprovalRejected,
        ErrorCode::ApprovalExpired,
        ErrorCode::RateLimited,
        ErrorCode::Locked,
        ErrorCode::TooLarge,
        ErrorCode::BinaryContent,
        ErrorCode::SensitiveFile,
        ErrorCode::RootOffline,
        ErrorCode::IoError,
        ErrorCode::UndoNotPossible,
        ErrorCode::CloudTransferDenied,
        ErrorCode::ProviderError,
        ErrorCode::SchemaTooNew,
        ErrorCode::ShuttingDown,
        ErrorCode::Internal,
    ];

    for code in all_codes {
        assert_eq!(code.is_retryable(), retryable.contains(&code), "{code:?}");
        let value = serde_json::to_value(code).expect("serialize code");
        let decoded: ErrorCode = serde_json::from_value(value.clone()).expect("deserialize code");
        assert_eq!(decoded, code);
    }

    assert_eq!(
        serde_json::to_value(ErrorCode::IoError).expect("io code"),
        json!("IO_ERROR")
    );
    assert_eq!(
        serde_json::to_value(ErrorCode::PathOutsideRoot).expect("path code"),
        json!("PATH_OUTSIDE_ROOT")
    );
    assert_eq!(
        serde_json::to_value(ErrorCode::ApprovalRequired).expect("approval code"),
        json!("APPROVAL_REQUIRED")
    );
    assert_eq!(
        serde_json::to_value(ErrorCode::SchemaTooNew).expect("schema code"),
        json!("SCHEMA_TOO_NEW")
    );
}

#[test]
fn nexus_error_data_matches_json_rpc_shape() {
    let error = NexusError::new(
        ErrorCode::PathOutsideRoot,
        "Path is outside of allowed roots",
    )
    .with_details(json!({ "path": "C:\\Windows" }));

    assert_eq!(
        serde_json::to_value(error.to_data()).expect("serialize data"),
        json!({
            "nexus_code": "PATH_OUTSIDE_ROOT",
            "retryable": false,
            "details": { "path": "C:\\Windows" }
        })
    );
}

#[test]
fn rpc_error_uses_nexus_error_code() {
    let error = NexusError::new(ErrorCode::Locked, "File is locked");
    let rpc_error = RpcError::from(error);

    assert_eq!(rpc_error.code, NEXUS_ERROR_CODE);
    assert_eq!(rpc_error.message, "File is locked");
    assert_eq!(
        rpc_error.data.expect("error data").nexus_code,
        ErrorCode::Locked
    );
}

#[test]
fn unknown_params_field_is_rejected() {
    let result = serde_json::from_str::<Request>(
        r#"{"method":"system.status","params":{"unexpected":true}}"#,
    );
    assert!(result.is_err(), "unknown params field must be rejected");
}

#[test]
fn unknown_params_field_is_rejected_in_rpc_envelope() {
    let result = serde_json::from_str::<RpcRequest>(
        r#"{"jsonrpc":"2.0","id":1,"method":"system.status","params":{"unexpected":true}}"#,
    );
    assert!(
        result.is_err(),
        "unknown params field must be rejected inside the envelope"
    );
}

#[test]
fn unknown_method_is_rejected() {
    let result = serde_json::from_str::<Request>(r#"{"method":"system.unknown","params":{}}"#);
    assert!(result.is_err(), "unknown method must be rejected");
}

#[test]
fn rpc_envelope_has_no_caller_context_members() {
    let request = RpcRequest {
        jsonrpc: JsonRpcVersion::V2,
        id: RpcId::Number(1),
        request: Request::SystemStatus(SystemStatusParams {}),
    };

    let value = serde_json::to_value(&request).expect("serialize rpc request");
    let object = value.as_object().expect("rpc request object");

    for field in ["principal", "session_id", "client"] {
        assert!(
            !object.contains_key(field),
            "caller context field `{field}` must not be part of the wire request"
        );
    }
}

#[test]
fn caller_context_fields_are_rejected_in_client_json() {
    // RequestContext implements no serde traits and is not part of Request/RpcRequest. The
    // transport sets the principal. Injected fields must be rejected, never converted into a
    // context.
    let json = r#"{
        "jsonrpc": "2.0",
        "id": 1,
        "method": "system.status",
        "params": {},
        "principal": "user:desktop",
        "session_id": "0193b0e0-0000-7000-8000-000000000000",
        "client": { "name": "evil-client", "version": "1.0" }
    }"#;

    let result = serde_json::from_str::<RpcRequest>(json);
    assert!(
        result.is_err(),
        "caller context fields must not be accepted from client JSON"
    );
}

#[test]
fn missing_params_are_rejected() {
    let result = serde_json::from_str::<Request>(r#"{"method":"system.status"}"#);
    assert!(result.is_err(), "missing params must be rejected");
}

#[test]
fn all_schemas_are_unique_objects() {
    let schemas = all_schemas();
    assert!(!schemas.is_empty());

    let mut names = HashSet::new();
    for (name, schema) in schemas {
        assert!(names.insert(name), "duplicate schema name: {name}");
        let value = schema.to_value();
        assert!(value.is_object(), "schema {name} is not an object");
    }
}

#[test]
fn id_types_are_uuid_v7() {
    assert_eq!(
        RootId::new().as_uuid().get_version(),
        Some(uuid::Version::SortRand)
    );
    assert_eq!(
        FileId::new().as_uuid().get_version(),
        Some(uuid::Version::SortRand)
    );
    assert_eq!(
        OperationId::new().as_uuid().get_version(),
        Some(uuid::Version::SortRand)
    );
    assert_eq!(
        SessionId::new().as_uuid().get_version(),
        Some(uuid::Version::SortRand)
    );
}

proptest! {
    #[test]
    fn id_types_roundtrip(bytes in any::<[u8; 16]>()) {
        let uuid = Uuid::from_bytes(bytes);

        let root = RootId::from_uuid(uuid);
        let file = FileId::from_uuid(uuid);
        let operation = OperationId::from_uuid(uuid);
        let session = SessionId::from_uuid(uuid);

        let root_json = serde_json::to_value(root).expect("serialize root id");
        prop_assert!(root_json.is_string());
        let decoded: RootId = serde_json::from_value(root_json).expect("deserialize root id");
        prop_assert_eq!(decoded, root);

        let file_json = serde_json::to_value(file).expect("serialize file id");
        prop_assert!(file_json.is_string());
        let decoded: FileId = serde_json::from_value(file_json).expect("deserialize file id");
        prop_assert_eq!(decoded, file);

        let operation_json = serde_json::to_value(operation).expect("serialize operation id");
        prop_assert!(operation_json.is_string());
        let decoded: OperationId =
            serde_json::from_value(operation_json).expect("deserialize operation id");
        prop_assert_eq!(decoded, operation);

        let session_json = serde_json::to_value(session).expect("serialize session id");
        prop_assert!(session_json.is_string());
        let decoded: SessionId =
            serde_json::from_value(session_json).expect("deserialize session id");
        prop_assert_eq!(decoded, session);
    }
}
