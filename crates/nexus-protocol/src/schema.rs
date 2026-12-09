//! JSON-schema export for every public protocol type (D-110).
//!
//! The schemas are the single source for generated TypeScript types and MCP tool schemas.

use schemars::{Schema, schema_for};

use crate::error::{ErrorCode, NexusError, NexusErrorData};
use crate::events::Event;
use crate::ids::{FileId, OperationId, RootId, SessionId};
use crate::methods::files::{
    ContentEncoding, FileEntryDto, FileFilter, FileKind, FileMetadataDto, FileSort,
    FilesGetMetadataParams, FilesListParams, FilesListResult, FilesOpenExternalParams,
    FilesOpenExternalResult, FilesReadParams, FilesReadResult, PathRef, ReadEncoding, SortOrder,
};
use crate::methods::roots::{
    RootDto, RootKind, RootStatus, RootsAddParams, RootsListParams, RootsListResult,
    RootsRemoveParams, RootsRemoveResult, RootsUpdateParams,
};
use crate::methods::settings::{
    SettingDto, SettingValue, SettingsGetParams, SettingsGetResult, SettingsSetParams,
    SettingsSetResult,
};
use crate::methods::system::{IndexStatusInfo, StatusInfo, SystemStatusParams};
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
        ("SystemStatusParams", schema_for!(SystemStatusParams)),
        ("StatusInfo", schema_for!(StatusInfo)),
        ("IndexStatusInfo", schema_for!(IndexStatusInfo)),
        ("Event", schema_for!(Event)),
        ("RootKind", schema_for!(RootKind)),
        ("RootStatus", schema_for!(RootStatus)),
        ("RootDto", schema_for!(RootDto)),
        ("RootsListParams", schema_for!(RootsListParams)),
        ("RootsListResult", schema_for!(RootsListResult)),
        ("RootsAddParams", schema_for!(RootsAddParams)),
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
        ("SettingDto", schema_for!(SettingDto)),
        ("SettingValue", schema_for!(SettingValue)),
        ("SettingsGetParams", schema_for!(SettingsGetParams)),
        ("SettingsGetResult", schema_for!(SettingsGetResult)),
        ("SettingsSetParams", schema_for!(SettingsSetParams)),
        ("SettingsSetResult", schema_for!(SettingsSetResult)),
        ("PathRef", schema_for!(PathRef)),
        ("ReadEncoding", schema_for!(ReadEncoding)),
        ("SortOrder", schema_for!(SortOrder)),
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
