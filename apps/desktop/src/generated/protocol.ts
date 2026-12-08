/* GENERATED – DO NOT EDIT.
 * Source: crates/nexus-protocol JSON schemas in generated/schema/.
 * Generator: apps/desktop/scripts/gen-types.mjs (npm run gen:types). */

/**
 * A stable NEXUS error code.
 *
 * The wire representation is `SCREAMING_SNAKE_CASE` and matches the table in API.md 4.
 */
export type ErrorCode =
  | "INVALID_ARGUMENT"
  | "UNSUPPORTED_VERSION"
  | "NOT_FOUND"
  | "ALREADY_EXISTS"
  | "CONFLICT"
  | "PATH_INVALID"
  | "PATH_OUTSIDE_ROOT"
  | "REPARSE_POINT_DENIED"
  | "PERMISSION_DENIED"
  | "APPROVAL_REQUIRED"
  | "APPROVAL_REJECTED"
  | "APPROVAL_EXPIRED"
  | "RATE_LIMITED"
  | "LOCKED"
  | "TOO_LARGE"
  | "BINARY_CONTENT"
  | "SENSITIVE_FILE"
  | "ROOT_OFFLINE"
  | "IO_ERROR"
  | "UNDO_NOT_POSSIBLE"
  | "CLOUD_TRANSFER_DENIED"
  | "PROVIDER_ERROR"
  | "SCHEMA_TOO_NEW"
  | "SHUTTING_DOWN"
  | "INTERNAL";

/**
 * Identifier of a file or folder entry.
 */
export type FileId = string;

/**
 * File system of a volume.
 */
export type FsType = "NTFS" | "ReFS" | "exFAT" | "FAT32" | "other";

/**
 * The JSON-RPC protocol version carried by every envelope (API.md 2).
 */
export type JsonRpcVersion = "2.0";

/**
 * A NEXUS protocol error.
 *
 * Errors never contain secrets or file contents. Richer context belongs in `details` only
 * where API.md 4 documents it.
 */
export interface NexusError {
  /**
   * The stable error code.
   */
  code:
    | "INVALID_ARGUMENT"
    | "UNSUPPORTED_VERSION"
    | "NOT_FOUND"
    | "ALREADY_EXISTS"
    | "CONFLICT"
    | "PATH_INVALID"
    | "PATH_OUTSIDE_ROOT"
    | "REPARSE_POINT_DENIED"
    | "PERMISSION_DENIED"
    | "APPROVAL_REQUIRED"
    | "APPROVAL_REJECTED"
    | "APPROVAL_EXPIRED"
    | "RATE_LIMITED"
    | "LOCKED"
    | "TOO_LARGE"
    | "BINARY_CONTENT"
    | "SENSITIVE_FILE"
    | "ROOT_OFFLINE"
    | "IO_ERROR"
    | "UNDO_NOT_POSSIBLE"
    | "CLOUD_TRANSFER_DENIED"
    | "PROVIDER_ERROR"
    | "SCHEMA_TOO_NEW"
    | "SHUTTING_DOWN"
    | "INTERNAL";
  /**
   * Optional structured details; never contains secrets or file contents.
   */
  details?: {
    [k: string]: unknown;
  };
  /**
   * A human-readable message.
   */
  message: string;
  /**
   * Whether the same request may succeed later.
   */
  retryable: boolean;
}

/**
 * The `data` object carried inside a JSON-RPC error response (API.md 2).
 */
export interface NexusErrorData {
  /**
   * Optional structured details; never contains secrets or file contents.
   */
  details?: {
    [k: string]: unknown;
  };
  /**
   * The stable NEXUS error code.
   */
  nexus_code:
    | "INVALID_ARGUMENT"
    | "UNSUPPORTED_VERSION"
    | "NOT_FOUND"
    | "ALREADY_EXISTS"
    | "CONFLICT"
    | "PATH_INVALID"
    | "PATH_OUTSIDE_ROOT"
    | "REPARSE_POINT_DENIED"
    | "PERMISSION_DENIED"
    | "APPROVAL_REQUIRED"
    | "APPROVAL_REJECTED"
    | "APPROVAL_EXPIRED"
    | "RATE_LIMITED"
    | "LOCKED"
    | "TOO_LARGE"
    | "BINARY_CONTENT"
    | "SENSITIVE_FILE"
    | "ROOT_OFFLINE"
    | "IO_ERROR"
    | "UNDO_NOT_POSSIBLE"
    | "CLOUD_TRANSFER_DENIED"
    | "PROVIDER_ERROR"
    | "SCHEMA_TOO_NEW"
    | "SHUTTING_DOWN"
    | "INTERNAL";
  /**
   * Whether the same request may succeed later.
   */
  retryable: boolean;
}

/**
 * Identifier of a recorded operation.
 */
export type OperationId = string;

/**
 * A protocol request, tagged by its method name.
 *
 * Serialized form: `{"method": "system.status", "params": {}}`.
 */
export type Request =
  | {
      method: "system.status";
      params: SystemStatusParams;
    }
  | {
      method: "roots.list";
      params: RootsListParams;
    }
  | {
      method: "roots.add";
      params: RootsAddParams;
    }
  | {
      method: "roots.update";
      params: RootsUpdateParams;
    }
  | {
      method: "roots.remove";
      params: RootsRemoveParams;
    }
  | {
      method: "volumes.list";
      params: VolumesListParams;
    };

/**
 * An internal, typed successful protocol response.
 *
 * The wire envelope ([`RpcResponse`]) serializes only the variant payload in `result`; the
 * method tag never appears on the wire.
 */
export type Response =
  | {
      method: "system.status";
      result: StatusInfo;
    }
  | {
      method: "roots.list";
      result: RootsListResult;
    }
  | {
      method: "roots.add";
      result: RootDto;
    }
  | {
      method: "roots.update";
      result: RootDto;
    }
  | {
      method: "roots.remove";
      result: RootsRemoveResult;
    }
  | {
      method: "volumes.list";
      result: VolumesListResult;
    };

/**
 * A storage root.
 */
export interface RootDto {
  /**
   * Time when the root was added, in Unix milliseconds.
   */
  created_at: number;
  /**
   * Name shown to the user.
   */
  display_name: string;
  /**
   * Free space of the volume in bytes, or `null` if it is offline.
   */
  free_bytes?: number | null;
  /**
   * File system of the volume.
   */
  fs_type: "NTFS" | "ReFS" | "exFAT" | "FAT32" | "other";
  /**
   * Native or managed.
   */
  kind: "native" | "managed";
  /**
   * Absolute path of the folder. For an offline root, the last known path.
   */
  path: string;
  /**
   * Identifier of the root.
   */
  root_id: string;
  /**
   * Availability.
   */
  status: "online" | "offline" | "error" | "scanning";
  /**
   * Size of the volume in bytes, or `null` if it is offline.
   */
  total_bytes?: number | null;
  /**
   * Label of the volume, or `null` if it has none.
   */
  volume_label?: string | null;
}

/**
 * Identifier of a configured storage root.
 */
export type RootId = string;

/**
 * Who owns the folder structure of a storage root.
 */
export type RootKind = "native" | "managed";

/**
 * Availability of a storage root.
 */
export type RootStatus = "online" | "offline" | "error" | "scanning";

/**
 * Parameters for `roots.add`.
 */
export interface RootsAddParams {
  /**
   * Name shown to the user, 1 to 100 characters. Defaults to the name of the folder.
   */
  display_name?: string | null;
  /**
   * Absolute path of an existing folder.
   */
  path: string;
}

/**
 * Parameters for `roots.list`. The method takes no parameters.
 */
export interface RootsListParams {}

/**
 * Result of `roots.list`.
 */
export interface RootsListResult {
  /**
   * Roots the caller may read, in the order in which they were added.
   */
  roots: RootDto[];
}

/**
 * Parameters for `roots.remove`.
 */
export interface RootsRemoveParams {
  /**
   * The root to remove from NEXUS. Its files are not touched.
   */
  root_id: string;
}

/**
 * Result of `roots.remove`.
 */
export interface RootsRemoveResult {
  /**
   * The root that was removed.
   */
  root_id: string;
}

/**
 * Parameters for `roots.update`.
 */
export interface RootsUpdateParams {
  /**
   * New name, 1 to 100 characters.
   */
  display_name: string;
  /**
   * The root to change.
   */
  root_id: string;
}

/**
 * A JSON-RPC error object (API.md 2 and 4).
 */
export interface RpcError {
  /**
   * JSON-RPC error code; NEXUS errors always use [`NEXUS_ERROR_CODE`].
   */
  code: number;
  /**
   * NEXUS error data.
   */
  data?: NexusErrorData | null;
  /**
   * Human-readable message.
   */
  message: string;
}

/**
 * A JSON-RPC error response envelope.
 *
 * Serialized form: `{"jsonrpc": "2.0", "id": 17, "error": {...}}`. `id` is `null` when the
 * request could not be read.
 */
export interface RpcErrorResponse {
  error: RpcError;
  /**
   * Correlation identifier copied from the request, or `null` if it was unreadable.
   */
  id?: RpcId | null;
  /**
   * The JSON-RPC protocol version.
   */
  jsonrpc: "2.0";
}

/**
 * A JSON-RPC request identifier: a number or a string (API.md 2).
 */
export type RpcId = number | string;

/**
 * A JSON-RPC request envelope.
 *
 * Serialized form: `{"jsonrpc": "2.0", "id": 1, "method": "system.status", "params": {}}`.
 */
export type RpcRequest = {
  /**
   * Correlation identifier chosen by the client.
   */
  id: number | string;
  /**
   * The JSON-RPC protocol version.
   */
  jsonrpc: "2.0";
} & (
  | {
      method: "system.status";
      params: SystemStatusParams;
    }
  | {
      method: "roots.list";
      params: RootsListParams;
    }
  | {
      method: "roots.add";
      params: RootsAddParams;
    }
  | {
      method: "roots.update";
      params: RootsUpdateParams;
    }
  | {
      method: "roots.remove";
      params: RootsRemoveParams;
    }
  | {
      method: "volumes.list";
      params: VolumesListParams;
    }
);

/**
 * A successful JSON-RPC response envelope.
 *
 * Serialized form: `{"jsonrpc": "2.0", "id": 1, "result": {...}}`. `result` contains only the
 * method-specific payload (for `system.status` that is [`StatusInfo`]); the method is implied by
 * the request. `id` is `null` when the request could not be read.
 */
export interface RpcResponse {
  /**
   * Correlation identifier copied from the request, or `null` if it was unreadable.
   */
  id?: RpcId | null;
  /**
   * The JSON-RPC protocol version.
   */
  jsonrpc: "2.0";
  result: StatusInfo;
}

/**
 * Identifier of a client session.
 */
export type SessionId = string;

/**
 * Result of `system.status`: version, uptime, and root availability.
 */
export interface StatusInfo {
  /**
   * Protocol version in `"MAJOR.MINOR"` form.
   */
  protocol_version: string;
  /**
   * Number of roots that are currently online.
   */
  roots_online: number;
  /**
   * Total number of configured roots.
   */
  roots_total: number;
  /**
   * Version of the running NEXUS server.
   */
  server_version: string;
  /**
   * Server uptime in milliseconds.
   */
  uptime_ms: number;
}

/**
 * Parameters for `system.status`. The method takes no parameters.
 */
export interface SystemStatusParams {}

/**
 * A volume that is currently available.
 */
export interface VolumeDto {
  /**
   * Free space in bytes.
   */
  free_bytes: number;
  /**
   * File system.
   */
  fs_type: "NTFS" | "ReFS" | "exFAT" | "FAT32" | "other";
  /**
   * Whether Windows reports a removable medium.
   */
  is_removable: boolean;
  /**
   * Label, or `null` if the volume has none.
   */
  label?: string | null;
  /**
   * Drive letters and folders where the volume is mounted, for example `D:\`.
   */
  mount_points: string[];
  /**
   * Size in bytes.
   */
  total_bytes: number;
  /**
   * Volume GUID path. It stays the same when the drive letter changes.
   */
  volume_id: string;
}

/**
 * Parameters for `volumes.list`. The method takes no parameters.
 */
export interface VolumesListParams {}

/**
 * Result of `volumes.list`.
 */
export interface VolumesListResult {
  /**
   * Volumes that are available and mounted at a drive letter or folder.
   */
  volumes: VolumeDto[];
}
