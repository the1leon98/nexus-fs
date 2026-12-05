//! Contract tests against the golden files in `tests/golden/` (API.md 9).

use nexus_protocol::{
    ErrorCode, JsonRpcVersion, NexusError, Request, Response, RpcError, RpcErrorResponse,
    RpcRequest, RpcResponse, StatusInfo, SystemStatusParams,
};
use serde::Serialize;
use serde_json::Value;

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
    }
}

#[test]
fn system_status_request_matches_golden() {
    let request = RpcRequest {
        jsonrpc: JsonRpcVersion::V2,
        id: 1,
        request: Request::SystemStatus(SystemStatusParams {}),
    };

    assert_matches_golden(&request, include_str!("golden/system.status.request.json"));
}

#[test]
fn system_status_response_matches_golden() {
    let response = RpcResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: 1,
        response: Response::SystemStatus(status_info()),
    };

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
    .with_details(serde_json::json!({ "path": "C:\\Windows" }));
    let response = RpcErrorResponse {
        jsonrpc: JsonRpcVersion::V2,
        id: 17,
        error: RpcError::from(error),
    };

    assert_matches_golden(&response, include_str!("golden/system.status.error.json"));
}

#[test]
fn golden_request_deserializes_to_typed_request() {
    let request: RpcRequest =
        serde_json::from_str(include_str!("golden/system.status.request.json"))
            .expect("parse request golden");

    assert_eq!(request.id, 1);
    assert_eq!(
        request.request,
        Request::SystemStatus(SystemStatusParams {})
    );
}

#[test]
fn golden_response_deserializes_to_typed_response() {
    let response: RpcResponse =
        serde_json::from_str(include_str!("golden/system.status.response.json"))
            .expect("parse response golden");

    assert_eq!(response.id, 1);
    assert_eq!(response.response, Response::SystemStatus(status_info()));
}

#[test]
fn golden_error_deserializes_to_typed_error() {
    let response: RpcErrorResponse =
        serde_json::from_str(include_str!("golden/system.status.error.json"))
            .expect("parse error golden");

    assert_eq!(response.id, 17);
    let data = response.error.data.expect("error data");
    assert_eq!(data.nexus_code, ErrorCode::PathOutsideRoot);
    assert!(!data.retryable);
}
