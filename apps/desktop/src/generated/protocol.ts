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
export type Request = {
  method: "system.status";
  params: SystemStatusParams;
};

/**
 * An internal, typed successful protocol response.
 *
 * The wire envelope ([`RpcResponse`]) serializes only the variant payload in `result`; the
 * method tag never appears on the wire.
 */
export type Response = {
  method: "system.status";
  result: StatusInfo;
};

/**
 * Identifier of a configured storage root.
 */
export type RootId = string;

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
} & {
  method: "system.status";
  params: SystemStatusParams;
};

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
