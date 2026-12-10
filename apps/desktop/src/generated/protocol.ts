/* GENERATED – DO NOT EDIT.
 * Source: crates/nexus-protocol JSON schemas in generated/schema/.
 * Generator: apps/desktop/scripts/gen-types.mjs (npm run gen:types). */

/**
 * Encoding that was found by `files.read`.
 */
export type ContentEncoding = "utf8" | "utf16le" | "utf16be" | "base64";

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
 * An event that the core sends to subscribed clients.
 */
export type Event =
  | {
      /**
       * Whether this run finished.
       */
      done: boolean;
      event: "index.progress";
      /**
       * Files that were written so far.
       */
      files: number;
      /**
       * Folders that were written so far, including the root.
       */
      folders: number;
      /**
       * The root that is being indexed.
       */
      root_id: string;
    }
  | {
      event: "index.changed";
      /**
       * The folder whose content changed, relative to the root; empty for the root itself.
       */
      rel_path: string;
      /**
       * The root whose index changed.
       */
      root_id: string;
    }
  | {
      event: "root.status_changed";
      /**
       * The affected root.
       */
      root_id: string;
      /**
       * The new availability.
       */
      status: "online" | "offline" | "error" | "scanning";
    };

/**
 * An entry of a folder.
 */
export interface FileEntryDto {
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Whether the entry is marked as hidden.
   */
  hidden: boolean;
  /**
   * What the entry is.
   */
  kind: "folder" | "file" | "link";
  /**
   * Time of the last change in Unix milliseconds.
   */
  modified_at: number;
  /**
   * Name exactly as stored on disk.
   */
  name: string;
  /**
   * Whether the entry is marked as read-only.
   */
  read_only: boolean;
  /**
   * Path below the storage root.
   */
  rel_path: string;
  /**
   * Size in bytes, or `null` for everything but files.
   */
  size?: number | null;
}

/**
 * Restricts a listing.
 */
export interface FileFilter {
  /**
   * Only files with one of these extensions, ignoring case. Folders are not affected.
   */
  ext?: string[];
  /**
   * Only entries of this kind.
   */
  kind?: FileKind | null;
}

/**
 * Identifier of a file or folder entry.
 */
export type FileId = string;

/**
 * What an entry is.
 */
export type FileKind = "folder" | "file" | "link";

/**
 * Result of `files.get_metadata`.
 */
export interface FileMetadataDto {
  /**
   * Hash of the content as `blake3:<hex>`, or `null` if it was not requested or for folders.
   */
  content_hash?: string | null;
  entry: FileEntryDto;
  /**
   * Number of names (hard links) of the file.
   */
  link_count: number;
  /**
   * Absolute path.
   */
  path: string;
  /**
   * The storage root that contains the object.
   */
  root_id: string;
}

/**
 * Property by which a folder is sorted. Folders always come first.
 */
export type FileSort = "name" | "modified" | "size" | "kind";

/**
 * Parameters for `files.get_metadata`.
 */
export interface FilesGetMetadataParams {
  /**
   * Whether to calculate `content_hash`, which reads the whole file.
   */
  include_hash?: boolean;
  /**
   * The file or folder.
   */
  target:
    | {
        /**
         * Identifier of the entry.
         */
        file_id: string;
      }
    | {
        /**
         * Absolute path, for example `D:\Projects\a.txt`.
         */
        path: string;
      }
    | {
        /**
         * Path below the root. Empty for the root itself.
         */
        rel_path: string;
        /**
         * The storage root.
         */
        root_id: string;
      };
}

/**
 * Parameters for `files.list`.
 */
export interface FilesListParams {
  /**
   * `next_cursor` of the previous page. The other parameters must stay the same.
   */
  cursor?: string | null;
  filter?: FileFilter;
  /**
   * Maximum number of entries, 1 to 1000. Defaults to 200.
   */
  limit?: number | null;
  /**
   * Direction of sorting.
   */
  order?: "asc" | "desc";
  /**
   * Folder below the root. Empty for the root itself.
   */
  rel_path?: string;
  /**
   * The storage root.
   */
  root_id: string;
  /**
   * Property to sort by.
   */
  sort?: "name" | "modified" | "size" | "kind";
}

/**
 * Result of `files.list`.
 */
export interface FilesListResult {
  /**
   * Number of files and links on all pages.
   */
  files: number;
  /**
   * Number of folders on all pages.
   */
  folders: number;
  /**
   * Age of the data if it comes from the index, or `null` if it was read from disk.
   */
  index_fresh_at?: number | null;
  /**
   * Entries of this page.
   */
  items: FileEntryDto[];
  /**
   * Cursor for the next page, or `null` on the last page.
   */
  next_cursor?: string | null;
  /**
   * Number of entries that are missing because their names are not valid Unicode.
   */
  skipped: number;
}

/**
 * Parameters for `files.open_external`.
 */
export interface FilesOpenExternalParams {
  /**
   * The file.
   */
  target:
    | {
        /**
         * Identifier of the entry.
         */
        file_id: string;
      }
    | {
        /**
         * Absolute path, for example `D:\Projects\a.txt`.
         */
        path: string;
      }
    | {
        /**
         * Path below the root. Empty for the root itself.
         */
        rel_path: string;
        /**
         * The storage root.
         */
        root_id: string;
      };
}

/**
 * Result of `files.open_external`. It has no content.
 */
export interface FilesOpenExternalResult {}

/**
 * Parameters for `files.read`.
 */
export interface FilesReadParams {
  /**
   * How to return the content.
   */
  encoding?: "auto" | "utf8" | "base64";
  /**
   * Maximum number of bytes, 4 bytes to 8 MiB. Defaults to 1 MiB.
   */
  max_bytes?: number | null;
  /**
   * Position of the first byte.
   */
  offset?: number;
  /**
   * The file.
   */
  target:
    | {
        /**
         * Identifier of the entry.
         */
        file_id: string;
      }
    | {
        /**
         * Absolute path, for example `D:\Projects\a.txt`.
         */
        path: string;
      }
    | {
        /**
         * Path below the root. Empty for the root itself.
         */
        rel_path: string;
        /**
         * The storage root.
         */
        root_id: string;
      };
}

/**
 * Result of `files.read`.
 */
export interface FilesReadResult {
  /**
   * Text without byte order mark, or Base64.
   */
  content: string;
  /**
   * Encoding of the file or of `content`.
   */
  encoding: "utf8" | "utf16le" | "utf16be" | "base64";
  /**
   * Hash of exactly this content as `blake3:<hex>`, or `null` if only a part was read.
   */
  hash?: string | null;
  /**
   * Offset for reading on. Characters are never split between two parts.
   */
  next_offset: number;
  /**
   * Size of the whole file in bytes.
   */
  total_size: number;
  /**
   * Whether the file continues at `next_offset`.
   */
  truncated: boolean;
}

/**
 * File system of a volume.
 */
export type FsType = "NTFS" | "ReFS" | "exFAT" | "FAT32" | "other";

/**
 * Progress of the index across all roots.
 */
export interface IndexStatusInfo {
  /**
   * Files that the running runs wrote so far, summed over all roots.
   */
  files: number;
  /**
   * Folders that the running runs wrote so far, summed over all roots.
   */
  folders: number;
  /**
   * End of the last successful run over all roots, in Unix milliseconds.
   *
   * Comes from `scan_runs`, so the status survives a restart. Absent while no run has finished.
   */
  last_finished_at?: number | null;
  /**
   * Whether at least one root is being indexed right now.
   */
  scanning: boolean;
}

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
 * Refers to a file or folder in exactly one of three ways.
 */
export type PathRef =
  | {
      /**
       * Identifier of the entry.
       */
      file_id: string;
    }
  | {
      /**
       * Absolute path, for example `D:\Projects\a.txt`.
       */
      path: string;
    }
  | {
      /**
       * Path below the root. Empty for the root itself.
       */
      rel_path: string;
      /**
       * The storage root.
       */
      root_id: string;
    };

/**
 * How `files.read` returns the content.
 */
export type ReadEncoding = "auto" | "utf8" | "base64";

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
    }
  | {
      method: "files.list";
      params: FilesListParams;
    }
  | {
      method: "files.get_metadata";
      params: FilesGetMetadataParams;
    }
  | {
      method: "files.read";
      params: FilesReadParams;
    }
  | {
      method: "files.open_external";
      params: FilesOpenExternalParams;
    }
  | {
      method: "settings.get";
      params: SettingsGetParams;
    }
  | {
      method: "settings.set";
      params: SettingsSetParams;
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
    }
  | {
      method: "files.list";
      result: FilesListResult;
    }
  | {
      method: "files.get_metadata";
      result: FileMetadataDto;
    }
  | {
      method: "files.read";
      result: FilesReadResult;
    }
  | {
      method: "files.open_external";
      result: FilesOpenExternalResult;
    }
  | {
      method: "settings.get";
      result: SettingsGetResult;
    }
  | {
      method: "settings.set";
      result: SettingsSetResult;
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
  | {
      method: "files.list";
      params: FilesListParams;
    }
  | {
      method: "files.get_metadata";
      params: FilesGetMetadataParams;
    }
  | {
      method: "files.read";
      params: FilesReadParams;
    }
  | {
      method: "files.open_external";
      params: FilesOpenExternalParams;
    }
  | {
      method: "settings.get";
      params: SettingsGetParams;
    }
  | {
      method: "settings.set";
      params: SettingsSetParams;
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
 * One setting with its current value.
 */
export interface SettingDto {
  /**
   * Key in dot notation.
   */
  key: string;
  /**
   * Stored value or the documented default.
   */
  value: boolean | number;
}

/**
 * A value of a setting. Only the types that the core knows are part of the protocol.
 */
export type SettingValue = boolean | number;

/**
 * Parameters for `settings.get`.
 */
export interface SettingsGetParams {
  /**
   * Only these keys. Without it every known setting is returned.
   */
  keys?: string[] | null;
}

/**
 * Result of `settings.get`.
 */
export interface SettingsGetResult {
  /**
   * The requested settings in the requested order, or all known settings.
   */
  settings: SettingDto[];
}

/**
 * Parameters for `settings.set`.
 */
export interface SettingsSetParams {
  /**
   * Key in dot notation. Only the keys that the core allows are accepted.
   */
  key: string;
  /**
   * New value. Its type and range must match the key.
   */
  value: boolean | number;
}

/**
 * Result of `settings.set`.
 */
export interface SettingsSetResult {
  setting: SettingDto;
}

/**
 * Direction of sorting.
 */
export type SortOrder = "asc" | "desc";

/**
 * Result of `system.status`: version, uptime, root availability, and index progress.
 */
export interface StatusInfo {
  /**
   * Index progress, if roots are configured. Optional so that the protocol stays 1.x.
   */
  index?: IndexStatusInfo | null;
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
