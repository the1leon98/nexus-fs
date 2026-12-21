/* GENERATED – DO NOT EDIT.
 * Source: crates/nexus-protocol JSON schemas in generated/schema/.
 * Generator: apps/desktop/scripts/gen-types.mjs (npm run gen:types). */

/**
 * An agent profile as the desktop client sees it.
 */
export interface AgentProfileDto {
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Name shown to the user.
   */
  display_name: string;
  /**
   * Disabled profiles are denied every request.
   */
  enabled: boolean;
  /**
   * Maximum bytes returned by `files.read` for this agent.
   */
  max_read_bytes: number;
  /**
   * Slug used as `agent:<profile_id>`, `[a-z0-9-]{2,40}`.
   */
  profile_id: string;
  /**
   * Maximum calls per minute (enforced from S6-08).
   */
  rate_limit_per_min: number;
  /**
   * Time of the last change in Unix milliseconds.
   */
  updated_at: number;
}

/**
 * Parameters for `ai.cancel`.
 */
export interface AiCancelParams {
  /**
   * Identifier of the running chat request.
   */
  request_id: string;
}

/**
 * Result of `ai.cancel`.
 */
export interface AiCancelResult {
  /**
   * `true` when a running request of this client was cancelled.
   */
  cancelled: boolean;
  /**
   * Identifier of the request that was addressed.
   */
  request_id: string;
}

/**
 * One message of a chat request.
 */
export interface AiChatMessageDto {
  /**
   * Message text. It is treated as untrusted text and never logged or audited.
   */
  content: string;
  /**
   * `system`, `user`, or `assistant`.
   */
  role: string;
}

/**
 * Parameters for `ai.chat`.
 */
export interface AiChatParams {
  /**
   * Key 3: the human confirmed sending the concrete files in this request.
   */
  confirmed?: boolean;
  /**
   * Optional context from `ai.prepare_context`; usable once and only once.
   */
  context_id?: string | null;
  /**
   * Conversation messages, oldest first.
   */
  messages: AiChatMessageDto[];
  /**
   * Model name to ask for.
   */
  model: string;
  /**
   * Provider to send the request to.
   */
  provider_id: string;
  /**
   * Client-chosen identifier of this request, used for events and `ai.cancel`.
   */
  request_id: string;
}

/**
 * Result of `ai.chat`. The answer arrives as `ai.chunk`/`ai.done`/`ai.error` events.
 */
export interface AiChatResult {
  /**
   * Identifier of the accepted request.
   */
  request_id: string;
}

/**
 * One file included in the context preview.
 */
export interface AiContextFileDto {
  /**
   * Size of the file in bytes.
   */
  bytes: number;
  /**
   * Content hash in the form `blake3:<hex>`.
   */
  hash: string;
  /**
   * Path relative to the root.
   */
  path: string;
  /**
   * Storage root of the file.
   */
  root_id: string;
}

/**
 * One file requested for the context preview.
 */
export interface AiContextFileRef {
  /**
   * Path of the file relative to the root.
   */
  path: string;
  /**
   * Storage root that contains the file.
   */
  root_id: string;
}

/**
 * Why a requested file was left out of the context preview.
 */
export type AiContextSkipReason = "SENSITIVE_FILE" | "BINARY_CONTENT";

/**
 * A key or confirmation that is still missing before file contents may be sent.
 */
export type AiMissingKey = "provider_allow_file_content" | "root_ai_cloud_allowed" | "user_confirmation";

/**
 * Parameters for `ai.prepare_context`.
 */
export interface AiPrepareContextParams {
  /**
   * Files to preview, at most 50.
   */
  files: AiContextFileRef[];
  /**
   * Provider the context is prepared for.
   */
  provider_id: string;
}

/**
 * Result of `ai.prepare_context`.
 */
export interface AiPrepareContextResult {
  /**
   * Opaque identifier of the in-memory context, valid for ten minutes and once.
   */
  context_id: string;
  /**
   * Effective locality of the provider (`local` only for a loopback URL, D-146).
   */
  effective_locality: "local" | "cloud";
  /**
   * Files included in the context, with bytes and hashes.
   */
  files: AiContextFileDto[];
  /**
   * Whether sending this context would leave this PC.
   */
  leaves_device: boolean;
  /**
   * Keys or confirmation that are still missing for sending these files.
   */
  missing_keys: AiMissingKey[];
  provider: AiProviderDto;
  /**
   * Files skipped because of the protection list or non-text content.
   */
  skipped: AiSkippedFileDto[];
  /**
   * Total bytes of all included files.
   */
  total_bytes: number;
}

/**
 * An AI provider as the desktop client sees it.
 */
export interface AiProviderDto {
  /**
   * Whether file contents may be sent to this provider.
   */
  allow_file_content: boolean;
  /**
   * Base URL of the OpenAI-compatible server.
   */
  base_url: string;
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Default model name.
   */
  default_model: string;
  /**
   * Name shown to the user.
   */
  display_name: string;
  /**
   * Effective locality: `cloud` when `local` is configured with a non-loopback URL (D-146).
   */
  effective_locality: "local" | "cloud";
  /**
   * Whether the provider is enabled.
   */
  enabled: boolean;
  /**
   * Whether a key is stored in the credential manager. The key itself is never returned.
   */
  has_secret: boolean;
  /**
   * Adapter kind.
   */
  kind: "openai_compatible";
  /**
   * Configured locality.
   */
  locality: "local" | "cloud";
  /**
   * Stable slug identifying the provider and its secret entry.
   */
  provider_id: string;
  /**
   * Time of the last change in Unix milliseconds.
   */
  updated_at: number;
}

/**
 * Provider adapter kind (DATABASE.md 6.18).
 */
export type AiProviderKindDto = "openai_compatible";

/**
 * Configured locality of a provider (DATABASE.md 6.18, D-146).
 */
export type AiProviderLocalityDto = "local" | "cloud";

/**
 * Parameters for `ai.providers.add`.
 */
export interface AiProvidersAddParams {
  /**
   * Whether file contents may be sent to this provider. Defaults to `false`.
   */
  allow_file_content?: boolean | null;
  /**
   * Base URL: `https://...` or a loopback `http://` URL.
   */
  base_url: string;
  /**
   * Default model name.
   */
  default_model: string;
  /**
   * Name shown to the user.
   */
  display_name: string;
  /**
   * Whether the provider is enabled. Defaults to `true`.
   */
  enabled?: boolean | null;
  /**
   * Adapter kind.
   */
  kind: "openai_compatible";
  /**
   * Configured locality.
   */
  locality: "local" | "cloud";
  /**
   * Slug of the new provider, `[a-z0-9-]{2,40}`.
   */
  provider_id: string;
}

/**
 * Result of `ai.providers.add`.
 */
export interface AiProvidersAddResult {
  provider: AiProviderDto;
}

/**
 * Parameters for `ai.providers.list`. The method takes no parameters.
 */
export interface AiProvidersListParams {}

/**
 * Result of `ai.providers.list`.
 */
export interface AiProvidersListResult {
  /**
   * Providers in the order in which they were created.
   */
  providers: AiProviderDto[];
}

/**
 * Parameters for `ai.providers.remove`.
 */
export interface AiProvidersRemoveParams {
  /**
   * Provider to remove together with its credential entry.
   */
  provider_id: string;
}

/**
 * Result of `ai.providers.remove`.
 */
export interface AiProvidersRemoveResult {
  /**
   * The removed provider.
   */
  provider_id: string;
}

/**
 * Parameters for `ai.providers.set_secret`.
 */
export interface AiProvidersSetSecretParams {
  /**
   * Provider whose key is stored.
   */
  provider_id: string;
  /**
   * The API key. It is never returned, logged, or stored in SQLite.
   */
  secret: string;
}

/**
 * Result of `ai.providers.set_secret`. Contains no secret.
 */
export interface AiProvidersSetSecretResult {
  /**
   * Always `true` after a successful call.
   */
  has_secret: boolean;
  /**
   * Provider whose key was stored.
   */
  provider_id: string;
}

/**
 * Parameters for `ai.providers.test`.
 */
export interface AiProvidersTestParams {
  /**
   * Provider to test.
   */
  provider_id: string;
}

/**
 * Result of `ai.providers.test`.
 */
export interface AiProvidersTestResult {
  /**
   * Time the test took in milliseconds.
   */
  duration_ms: number;
  /**
   * Models reported by `GET {base_url}/v1/models`.
   */
  models: string[];
  /**
   * `true` when the provider answered.
   */
  ok: boolean;
  /**
   * Tested provider.
   */
  provider_id: string;
}

/**
 * Parameters for `ai.providers.update`. Omitted fields stay unchanged.
 */
export interface AiProvidersUpdateParams {
  /**
   * New permission for file contents.
   */
  allow_file_content?: boolean | null;
  /**
   * New base URL.
   */
  base_url?: string | null;
  /**
   * New default model.
   */
  default_model?: string | null;
  /**
   * New display name.
   */
  display_name?: string | null;
  /**
   * New enabled state.
   */
  enabled?: boolean | null;
  /**
   * New adapter kind.
   */
  kind?: AiProviderKindDto | null;
  /**
   * New configured locality.
   */
  locality?: AiProviderLocalityDto | null;
  /**
   * Provider to change.
   */
  provider_id: string;
}

/**
 * Result of `ai.providers.update`.
 */
export interface AiProvidersUpdateResult {
  provider: AiProviderDto;
}

/**
 * One requested file that was skipped in the context preview.
 */
export interface AiSkippedFileDto {
  /**
   * Path relative to the root.
   */
  path: string;
  /**
   * Why the file was skipped. No content or hash is included.
   */
  reason: "SENSITIVE_FILE" | "BINARY_CONTENT";
  /**
   * Storage root of the file.
   */
  root_id: string;
}

/**
 * What a human chose in `approvals.decide`.
 */
export type ApprovalDecision = "approve" | "reject";

/**
 * A unified diff for a text edit, capped at 64 KiB.
 */
export interface ApprovalDiffDto {
  /**
   * The cap in bytes.
   */
  limit_bytes: number;
  /**
   * Path of the changed file.
   */
  path: string;
  /**
   * Unified diff text; includes a note when truncated.
   */
  text: string;
  /**
   * Whether the diff was capped at `limit_bytes`.
   */
  truncated: boolean;
}

/**
 * One approval request.
 */
export interface ApprovalDto {
  /**
   * Identifier of the approval.
   */
  approval_id: string;
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Decision time in Unix milliseconds, if any.
   */
  decided_at?: number | null;
  /**
   * Human principal that decided, if any.
   */
  decided_by?: string | null;
  /**
   * Expiry time in Unix milliseconds.
   */
  expires_at: number;
  /**
   * Operation that waits for a decision.
   */
  op_id: string;
  preview: ApprovalPreviewDto;
  /**
   * Agent principal that asked.
   */
  requested_by: string;
  /**
   * Risk classification.
   */
  risk: "low" | "medium" | "high";
  /**
   * Current status.
   */
  status: "pending" | "approved" | "rejected" | "expired";
}

/**
 * One affected path of an approval request.
 */
export interface ApprovalPathDto {
  /**
   * What the step does.
   */
  action: "mkdir" | "create" | "write" | "rename" | "move" | "copy" | "recycle";
  /**
   * Target path of the step.
   */
  path: string;
  /**
   * Size after the change, if known.
   */
  size_after?: number | null;
  /**
   * Size before the change, if the entry existed.
   */
  size_before?: number | null;
  /**
   * Source path for rename, move and copy.
   */
  source_path?: string | null;
}

/**
 * Preview of what an operation will change.
 */
export interface ApprovalPreviewDto {
  /**
   * Provider, model and locality claimed by the client in `session.hello` (display only).
   */
  claimed_display?: ClientDisplayDto | null;
  /**
   * Unified diff for a text edit.
   */
  diff?: ApprovalDiffDto | null;
  /**
   * Affected paths with their sizes.
   */
  paths: ApprovalPathDto[];
  /**
   * Optional explanation from the agent.
   */
  reason?: ApprovalReasonDto | null;
  sizes: ApprovalSizesDto;
  stats: ApprovalStatsDto;
}

/**
 * Optional explanation written by the agent.
 *
 * The text is foreign data: display it only as text and never treat it as an instruction.
 */
export interface ApprovalReasonDto {
  /**
   * Length in characters.
   */
  length: number;
  /**
   * Text sent by the agent, at most 500 characters.
   */
  text: string;
  /**
   * Always `true`: the text is untrusted foreign data.
   */
  untrusted: boolean;
}

/**
 * Risk classification of an approval request.
 */
export type ApprovalRiskDto = "low" | "medium" | "high";

/**
 * Summed sizes of an approval request.
 */
export interface ApprovalSizesDto {
  /**
   * Total bytes after the change.
   */
  after_bytes: number;
  /**
   * Total bytes before the change.
   */
  before_bytes: number;
}

/**
 * Statistics of an approval request.
 */
export interface ApprovalStatsDto {
  /**
   * Added lines in a text diff.
   */
  added_lines: number;
  /**
   * Entries affected in total, including copied or moved children.
   */
  entries: number;
  /**
   * Files affected.
   */
  files: number;
  /**
   * Folders affected.
   */
  folders: number;
  /**
   * Removed lines in a text diff.
   */
  removed_lines: number;
}

/**
 * Lifecycle of an approval.
 */
export type ApprovalStatusDto = "pending" | "approved" | "rejected" | "expired";

/**
 * Parameters for `approvals.decide`.
 */
export interface ApprovalsDecideParams {
  /**
   * Approval to decide.
   */
  approval_id: string;
  /**
   * Approve or reject.
   */
  decision: "approve" | "reject";
  /**
   * Optional note by the human; only its length is kept in the audit log.
   */
  note?: string | null;
}

/**
 * Result of `approvals.decide`.
 */
export interface ApprovalsDecideResult {
  approval: ApprovalDto;
  operation: OperationResultDto;
}

/**
 * Parameters for `approvals.list`.
 */
export interface ApprovalsListParams {}

/**
 * Result of `approvals.list`: approvals that still wait for a decision.
 */
export interface ApprovalsListResult {
  /**
   * Pending approvals, oldest first.
   */
  approvals: ApprovalDto[];
}

/**
 * One audit event as the desktop audit view sees it.
 */
export interface AuditEventDto {
  /**
   * Structured details; never contains file contents or secrets.
   */
  details?: {
    [k: string]: unknown;
  };
  /**
   * Sequential identifier.
   */
  event_id: number;
  /**
   * What happened.
   */
  event_type:
    | "tool_call"
    | "op_executed"
    | "op_failed"
    | "permission_denied"
    | "approval_decided"
    | "settings_changed"
    | "tags_changed"
    | "ui_changed"
    | "grant_changed"
    | "provider_used"
    | "cloud_transfer"
    | "root_changed"
    | "recovery";
  /**
   * Related operation, if any.
   */
  op_id?: OperationId | null;
  /**
   * Caller, for example `agent:coding-agent` or `user:desktop`.
   */
  principal: string;
  /**
   * Path or object identifier, if any.
   */
  target?: string | null;
  /**
   * Event time in Unix milliseconds.
   */
  ts: number;
}

/**
 * Audit event types of the core (DATABASE.md 6.14).
 */
export type AuditEventTypeDto =
  | "tool_call"
  | "op_executed"
  | "op_failed"
  | "permission_denied"
  | "approval_decided"
  | "settings_changed"
  | "tags_changed"
  | "ui_changed"
  | "grant_changed"
  | "provider_used"
  | "cloud_transfer"
  | "root_changed"
  | "recovery";

/**
 * Parameters for `audit.export`.
 */
export interface AuditExportParams {
  /**
   * Only events at or after this time (Unix milliseconds).
   */
  created_after?: number | null;
  /**
   * Only events at or before this time (Unix milliseconds).
   */
  created_before?: number | null;
  /**
   * Only compute the file list and event count; write nothing.
   */
  dry_run?: boolean;
  /**
   * Only events of this type.
   */
  event_type?: AuditEventTypeDto | null;
  /**
   * Only events of this caller.
   */
  principal?: string | null;
  /**
   * Existing folder that receives the JSONL file.
   */
  target_dir: string;
}

/**
 * Result of `audit.export`.
 */
export interface AuditExportResult {
  /**
   * Canonical folder that receives the file.
   */
  directory: string;
  /**
   * Number of exported events.
   */
  event_count: number;
  /**
   * Name of the exported file inside `directory`.
   */
  file_name: string;
  /**
   * Whether the file was written (`false` for a dry run).
   */
  written: boolean;
}

/**
 * Parameters for `audit.list`.
 */
export interface AuditListParams {
  /**
   * Only events at or after this time (Unix milliseconds).
   */
  created_after?: number | null;
  /**
   * Only events at or before this time (Unix milliseconds).
   */
  created_before?: number | null;
  /**
   * `next_cursor` of the previous page. The other parameters must stay the same.
   */
  cursor?: string | null;
  /**
   * Only events of this type.
   */
  event_type?: AuditEventTypeDto | null;
  /**
   * Maximum number of events, 1 to 1000. Defaults to 200.
   */
  limit?: number | null;
  /**
   * Only events of this caller.
   */
  principal?: string | null;
}

/**
 * Result of `audit.list`.
 */
export interface AuditListResult {
  /**
   * Audit events, newest first.
   */
  events: AuditEventDto[];
  /**
   * Cursor for the next page, or `null` on the last page.
   */
  next_cursor?: string | null;
}

/**
 * Display information claimed by the client.
 *
 * These values are shown on agent cards and never used for authorization or any other
 * decision (API.md 3).
 */
export interface ClientDisplayDto {
  /**
   * Locality claimed by the client, for example `cloud` or `local`.
   */
  locality: string;
  /**
   * Model claimed by the client, for example `Claude`.
   */
  model: string;
  /**
   * Provider claimed by the client, for example `Anthropic`.
   */
  provider: string;
}

/**
 * Client identification sent in `session.hello`.
 */
export interface ClientHelloDto {
  /**
   * Optional display information for agent cards. Never used for authorization.
   */
  display?: ClientDisplayDto | null;
  /**
   * Kind of client software.
   */
  kind: "desktop" | "cli" | "mcp";
  /**
   * Client name, for example `nexus-mcp`.
   */
  name: string;
  /**
   * Client version, for example `0.1.0`.
   */
  version: string;
}

/**
 * The kind of client that opens a session.
 *
 * The server derives the principal from this value; the client cannot send a principal of its
 * own (API.md 3, SECURITY.md 2).
 */
export type ClientKind = "desktop" | "cli" | "mcp";

/**
 * What happens when the target name is already taken (API.md 5).
 */
export type ConflictPolicy = "fail" | "rename" | "replace";

/**
 * Encoding that was found by `files.read`.
 */
export type ContentEncoding = "utf8" | "utf16le" | "utf16be" | "base64";

/**
 * What `files.create` creates.
 */
export type CreateKind = "file" | "folder";

/**
 * Parameters for `diagnostics.report`.
 */
export interface DiagnosticsReportParams {
  /**
   * Only compute the file list; write nothing.
   */
  dry_run?: boolean;
  /**
   * Existing folder that receives the report folder.
   */
  target_dir: string;
}

/**
 * Result of `diagnostics.report`.
 */
export interface DiagnosticsReportResult {
  /**
   * Canonical folder that receives the report folder.
   */
  directory: string;
  /**
   * Files inside `directory`, relative to it and without secrets or file contents.
   */
  files: string[];
  /**
   * Name of the report folder inside `directory`.
   */
  folder_name: string;
  /**
   * Running NEXUS version.
   */
  version: string;
  /**
   * Windows version as `major.minor.build`.
   */
  windows_build: string;
  /**
   * Whether the folder was written (`false` for a dry run).
   */
  written: boolean;
}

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
  | "NOT_SUPPORTED"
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
    }
  | {
      /**
       * The new approval.
       */
      approval_id: string;
      event: "approval.created";
      /**
       * Deadline in Unix milliseconds.
       */
      expires_at: number;
      /**
       * The operation that waits.
       */
      op_id: string;
      /**
       * The agent principal that asked.
       */
      requested_by: string;
      /**
       * Risk classification.
       */
      risk: "low" | "medium" | "high";
    }
  | {
      /**
       * The decided approval.
       */
      approval_id: string;
      /**
       * Human principal that decided, or `None` for expiry.
       */
      decided_by?: string | null;
      event: "approval.decided";
      /**
       * The operation of the approval.
       */
      op_id: string;
      /**
       * New status: `approved`, `rejected` or `expired`.
       */
      status: "pending" | "approved" | "rejected" | "expired";
    }
  | {
      /**
       * Text delta from the model.
       */
      delta: string;
      event: "ai.chunk";
      /**
       * Identifier of the running chat request.
       */
      request_id: string;
    }
  | {
      event: "ai.done";
      /**
       * Identifier of the running chat request.
       */
      request_id: string;
      /**
       * Optional token usage reported by the provider.
       */
      usage?: {
        [k: string]: unknown;
      };
    }
  | {
      /**
       * Stable error code, for example `PROVIDER_ERROR`.
       */
      code: string;
      event: "ai.error";
      /**
       * Human-readable message without provider response text.
       */
      message: string;
      /**
       * Identifier of the running chat request.
       */
      request_id: string;
    };

/**
 * An entry of a folder.
 */
export interface FileEntryDto {
  /**
   * Stored folder colour, when the entry is in the index and has one.
   */
  color?: UiColor | null;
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
  /**
   * Tags of the entry, when it is in the index.
   */
  tags?: TagDto[];
  /**
   * Stable identity from the index; `null` when the folder was read from disk.
   */
  uid?: FileId | null;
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
 * Parameters for `files.copy`.
 */
export interface FilesCopyParams {
  /**
   * Allow replacing a file larger than the snapshot limit without a snapshot (D-108).
   */
  confirm_no_snapshot?: boolean;
  /**
   * What to do when a name is taken.
   */
  conflict?: "fail" | "rename" | "replace";
  /**
   * Only plan the operation without changing anything.
   */
  dry_run?: boolean;
  /**
   * Optional explanation by an agent, at most 500 characters (untrusted text).
   */
  reason?: string | null;
  /**
   * The folder that receives the copies.
   */
  target_dir:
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
   * Files and folders to copy. At most 1000 entries together.
   */
  targets: PathRef[];
}

/**
 * Parameters for `files.create`.
 */
export interface FilesCreateParams {
  /**
   * Allow replacing a file larger than the snapshot limit without a snapshot (D-108).
   */
  confirm_no_snapshot?: boolean;
  /**
   * What to do when the name is taken.
   */
  conflict?: "fail" | "rename" | "replace";
  /**
   * UTF-8 text of a new file, at most 8 MiB.
   */
  content?: string | null;
  /**
   * Only plan the operation without changing anything.
   */
  dry_run?: boolean;
  /**
   * Whether a file or a folder is created.
   */
  kind?: "file" | "folder";
  /**
   * Optional explanation by an agent, at most 500 characters (untrusted text).
   */
  reason?: string | null;
  /**
   * The new file or folder. Its folder must exist.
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
 * Parameters for `files.delete`.
 */
export interface FilesDeleteParams {
  /**
   * Only plan the operation without changing anything.
   */
  dry_run?: boolean;
  /**
   * Files and folders for the recycle bin. At most 1000.
   */
  targets: PathRef[];
}

/**
 * Parameters for `files.edit`.
 */
export interface FilesEditParams {
  /**
   * Allow changing a file larger than the snapshot limit without a snapshot (D-108).
   */
  confirm_no_snapshot?: boolean;
  /**
   * Only plan the operation without changing anything.
   */
  dry_run?: boolean;
  /**
   * Replacements; each `old_text` must occur exactly once.
   */
  edits?: TextEdit[];
  /**
   * Hash of the content that the caller read, as `blake3:<hex>`.
   */
  expected_hash: string;
  /**
   * Optional explanation by an agent, at most 500 characters (untrusted text).
   */
  reason?: string | null;
  /**
   * Replace the whole content instead of using `edits`.
   */
  replace_all?: string | null;
  /**
   * The text file.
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
 * Parameters for `files.move`.
 */
export interface FilesMoveParams {
  /**
   * Allow replacing a file larger than the snapshot limit without a snapshot (D-108).
   */
  confirm_no_snapshot?: boolean;
  /**
   * What to do when a name is taken.
   */
  conflict?: "fail" | "rename" | "replace";
  /**
   * Only plan the operation without changing anything.
   */
  dry_run?: boolean;
  /**
   * Optional explanation by an agent, at most 500 characters (untrusted text).
   */
  reason?: string | null;
  /**
   * The folder that receives them. It must lie in the same storage root.
   */
  target_dir:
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
   * Files and folders to move. At most 1000.
   */
  targets: PathRef[];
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
 * Parameters for `files.rename`.
 */
export interface FilesRenameParams {
  /**
   * Only plan the operation without changing anything.
   */
  dry_run?: boolean;
  /**
   * The new name without a path.
   */
  new_name: string;
  /**
   * Optional explanation by an agent, at most 500 characters (untrusted text).
   */
  reason?: string | null;
  /**
   * The file or folder to rename.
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
 * File system of a volume.
 */
export type FsType = "NTFS" | "ReFS" | "exFAT" | "FAT32" | "other";

/**
 * One permission grant of an agent profile on a root.
 */
export interface GrantDto {
  /**
   * Direct use or with human approval.
   */
  mode: "allow" | "approval_required";
  /**
   * The granted permission.
   */
  permission:
    | "filesystem.read"
    | "filesystem.search"
    | "filesystem.create"
    | "filesystem.modify"
    | "filesystem.move"
    | "filesystem.delete";
  /**
   * Profile whose principal is `agent:<profile_id>`.
   */
  profile_id: string;
  /**
   * Storage root the grant applies to.
   */
  root_id: string;
}

/**
 * How a permission is applied to an agent.
 */
export type GrantModeDto = "allow" | "approval_required";

/**
 * Parameters for `grants.list`.
 */
export interface GrantsListParams {
  /**
   * Only grants of this profile. Omitted lists all grants.
   */
  profile_id?: string | null;
}

/**
 * Result of `grants.list`.
 */
export interface GrantsListResult {
  /**
   * Grants ordered by profile, root and permission.
   */
  grants: GrantDto[];
}

/**
 * Parameters for `grants.set`.
 *
 * Either `assign_root = true` assigns the standard rights for the root (SECURITY.md 3), or
 * `permission` changes or removes a single right (`mode = null` removes it).
 */
export interface GrantsSetParams {
  /**
   * Assign the standard rights (read/search `allow`, create/modify/move `approval_required`).
   */
  assign_root?: boolean;
  /**
   * New mode, or `null` to remove the single permission.
   */
  mode?: GrantModeDto | null;
  /**
   * Single permission to change or remove; omitted with `assign_root`.
   */
  permission?: PermissionDto | null;
  /**
   * Profile whose principal is `agent:<profile_id>`.
   */
  profile_id: string;
  /**
   * Storage root the change applies to.
   */
  root_id: string;
}

/**
 * Result of `grants.set`: all grants of the profile on the root after the change.
 */
export interface GrantsSetResult {
  /**
   * Grants of the profile on the root, ordered by permission.
   */
  grants: GrantDto[];
}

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
    | "NOT_SUPPORTED"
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
    | "NOT_SUPPORTED"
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
 * What one step of an operation does (API.md 5).
 */
export type OperationActionDto = "mkdir" | "create" | "write" | "rename" | "move" | "copy" | "recycle";

/**
 * One operation with its steps.
 */
export interface OperationDetailDto {
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Stable error code of a failed operation.
   */
  error_code?: string | null;
  /**
   * End time in Unix milliseconds.
   */
  finished_at?: number | null;
  /**
   * Every step, in order.
   */
  items: OperationItemDetailDto[];
  /**
   * What the operation does.
   */
  kind: "create_file" | "create_dir" | "edit" | "write" | "rename" | "move" | "copy" | "delete" | "undo";
  /**
   * The recorded operation.
   */
  op_id: string;
  /**
   * Caller, for example `user:desktop`.
   */
  principal: string;
  /**
   * The storage root the operation worked in.
   */
  root_id?: RootId | null;
  /**
   * Start time in Unix milliseconds.
   */
  started_at?: number | null;
  /**
   * Its status.
   */
  status:
    | "previewed"
    | "pending_approval"
    | "approved"
    | "running"
    | "succeeded"
    | "failed"
    | "partially_failed"
    | "rejected"
    | "expired"
    | "undone";
  /**
   * Human-readable summary.
   */
  summary: string;
  /**
   * The operation that this one reverses.
   */
  undo_of?: OperationId | null;
  /**
   * The operation that reversed this one.
   */
  undone_by?: OperationId | null;
}

/**
 * Identifier of a recorded operation.
 */
export type OperationId = string;

/**
 * One step of an operation as the caller sees it.
 */
export interface OperationItemDetailDto {
  /**
   * What the step does.
   */
  action: "mkdir" | "create" | "write" | "rename" | "move" | "copy" | "recycle";
  /**
   * Target path at the time of the operation.
   */
  dst_path?: string | null;
  /**
   * Stable identifier of the entry, when it had one.
   */
  entry_uid?: FileId | null;
  /**
   * Stable code of a failed step.
   */
  error_code?: string | null;
  /**
   * Position of the step, starting at 0.
   */
  seq: number;
  /**
   * Snapshot that allows an undo.
   */
  snapshot_id?: string | null;
  /**
   * Source path at the time of the operation.
   */
  src_path?: string | null;
  /**
   * Final status of the step.
   */
  status: "pending" | "done" | "failed" | "rolled_back" | "skipped";
}

/**
 * One step of an operation as the caller sees it.
 */
export interface OperationItemDto {
  /**
   * What the step does.
   */
  action: "mkdir" | "create" | "write" | "rename" | "move" | "copy" | "recycle";
  /**
   * Stable code of a failed step.
   */
  error_code?: string | null;
  /**
   * Position of the step, starting at 0.
   */
  seq: number;
  /**
   * Final status of the step.
   */
  status: "pending" | "done" | "failed" | "rolled_back" | "skipped";
}

/**
 * Status of one step.
 */
export type OperationItemStatusDto = "pending" | "done" | "failed" | "rolled_back" | "skipped";

/**
 * What an operation does.
 */
export type OperationKindDto =
  "create_file" | "create_dir" | "edit" | "write" | "rename" | "move" | "copy" | "delete" | "undo";

/**
 * Result of a changing `files.*` method (API.md 5).
 */
export interface OperationResultDto {
  /**
   * Approval that waits for a decision, when the operation is `pending_approval`.
   */
  approval_id?: string | null;
  /**
   * Agent dry runs only: whether executing this request would need approval.
   */
  approval_required?: boolean | null;
  /**
   * Stable error code of a failed operation.
   */
  error_code?: string | null;
  /**
   * Every step, in order.
   */
  items: OperationItemDto[];
  /**
   * The recorded operation.
   */
  op_id: string;
  /**
   * Its status.
   */
  status:
    | "previewed"
    | "pending_approval"
    | "approved"
    | "running"
    | "succeeded"
    | "failed"
    | "partially_failed"
    | "rejected"
    | "expired"
    | "undone";
  /**
   * Human-readable summary.
   */
  summary: string;
}

/**
 * Lifecycle of an operation as the caller sees it (API.md 5).
 */
export type OperationStatusDto =
  | "previewed"
  | "pending_approval"
  | "approved"
  | "running"
  | "succeeded"
  | "failed"
  | "partially_failed"
  | "rejected"
  | "expired"
  | "undone";

/**
 * One operation in the history, without its steps.
 */
export interface OperationSummaryDto {
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Stable error code of a failed operation.
   */
  error_code?: string | null;
  /**
   * End time in Unix milliseconds.
   */
  finished_at?: number | null;
  /**
   * What the operation does.
   */
  kind: "create_file" | "create_dir" | "edit" | "write" | "rename" | "move" | "copy" | "delete" | "undo";
  /**
   * The recorded operation.
   */
  op_id: string;
  /**
   * Caller, for example `user:desktop`.
   */
  principal: string;
  /**
   * The storage root the operation worked in.
   */
  root_id?: RootId | null;
  /**
   * Start time in Unix milliseconds.
   */
  started_at?: number | null;
  /**
   * Its status.
   */
  status:
    | "previewed"
    | "pending_approval"
    | "approved"
    | "running"
    | "succeeded"
    | "failed"
    | "partially_failed"
    | "rejected"
    | "expired"
    | "undone";
  /**
   * Human-readable summary.
   */
  summary: string;
  /**
   * The operation that this one reverses.
   */
  undo_of?: OperationId | null;
  /**
   * The operation that reversed this one.
   */
  undone_by?: OperationId | null;
}

/**
 * Parameters for `ops.get`.
 */
export interface OpsGetParams {
  /**
   * The operation.
   */
  op_id: string;
}

/**
 * Result of `ops.get`.
 */
export interface OpsGetResult {
  operation: OperationDetailDto;
}

/**
 * Parameters for `ops.history`.
 */
export interface OpsHistoryParams {
  /**
   * Only operations created at or after this time.
   */
  created_after?: number | null;
  /**
   * Only operations created at or before this time.
   */
  created_before?: number | null;
  /**
   * `next_cursor` of the previous page. The other parameters must stay the same.
   */
  cursor?: string | null;
  /**
   * Maximum number of operations, 1 to 1000. Defaults to 200.
   */
  limit?: number | null;
  /**
   * Only operations of this caller. `user:*` may ask for any caller.
   */
  principal?: string | null;
  /**
   * Only operations in this status.
   */
  status?: OperationStatusDto | null;
}

/**
 * Result of `ops.history`.
 */
export interface OpsHistoryResult {
  /**
   * Cursor for the next page, or `null` on the last page.
   */
  next_cursor?: string | null;
  /**
   * Operations, newest first.
   */
  operations: OperationSummaryDto[];
}

/**
 * Parameters for `ops.undo`.
 */
export interface OpsUndoParams {
  /**
   * Only plan the undo without changing anything.
   */
  dry_run?: boolean;
  /**
   * The operation to reverse.
   */
  op_id: string;
  /**
   * Optional explanation by an agent, at most 500 characters (untrusted text).
   */
  reason?: string | null;
}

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
 * A grantable permission of an agent (DATABASE.md 6.13).
 */
export type PermissionDto =
  | "filesystem.read"
  | "filesystem.search"
  | "filesystem.create"
  | "filesystem.modify"
  | "filesystem.move"
  | "filesystem.delete";

/**
 * Where a pinned entry is shown.
 */
export type PinPlacement = "home" | "sidebar" | "both";

/**
 * One pinned entry.
 */
export interface PinnedEntryDto {
  /**
   * What the entry is.
   */
  kind: "folder" | "file" | "link";
  /**
   * Name exactly as stored on disk.
   */
  name: string;
  /**
   * Where the entry is shown.
   */
  placement: "home" | "sidebar" | "both";
  /**
   * Path below the storage root.
   */
  rel_path: string;
  /**
   * The storage root that contains the entry.
   */
  root_id: string;
}

/**
 * Parameters for `profiles.create`.
 */
export interface ProfilesCreateParams {
  /**
   * Name shown to the user.
   */
  display_name: string;
  /**
   * Whether the profile is active. Defaults to `true`.
   */
  enabled?: boolean | null;
  /**
   * Maximum bytes returned by `files.read`. Defaults to 1 MiB.
   */
  max_read_bytes?: number | null;
  /**
   * Slug of the new profile, `[a-z0-9-]{2,40}`.
   */
  profile_id: string;
  /**
   * Maximum calls per minute. Defaults to 120.
   */
  rate_limit_per_min?: number | null;
}

/**
 * Result of `profiles.create`.
 */
export interface ProfilesCreateResult {
  profile: AgentProfileDto;
}

/**
 * Parameters for `profiles.delete`.
 */
export interface ProfilesDeleteParams {
  /**
   * Profile to remove together with its grants.
   */
  profile_id: string;
}

/**
 * Result of `profiles.delete`.
 */
export interface ProfilesDeleteResult {
  /**
   * The removed profile.
   */
  profile_id: string;
}

/**
 * Parameters for `profiles.list`. The method takes no parameters.
 */
export interface ProfilesListParams {}

/**
 * Result of `profiles.list`.
 */
export interface ProfilesListResult {
  /**
   * Profiles in the order in which they were created.
   */
  profiles: AgentProfileDto[];
}

/**
 * Parameters for `profiles.update`. Omitted fields stay unchanged.
 */
export interface ProfilesUpdateParams {
  /**
   * New display name.
   */
  display_name?: string | null;
  /**
   * New enabled state.
   */
  enabled?: boolean | null;
  /**
   * New maximum bytes returned by `files.read`.
   */
  max_read_bytes?: number | null;
  /**
   * Profile to change.
   */
  profile_id: string;
  /**
   * New maximum calls per minute.
   */
  rate_limit_per_min?: number | null;
}

/**
 * Result of `profiles.update`.
 */
export interface ProfilesUpdateResult {
  profile: AgentProfileDto;
}

/**
 * A project with its files.
 */
export interface ProjectDto {
  /**
   * Hints for agents, at most 20,000 characters.
   */
  ai_context?: string | null;
  /**
   * Creation time in Unix milliseconds.
   */
  created_at: number;
  /**
   * Optional description.
   */
  description?: string | null;
  /**
   * Files of the project, key files first.
   */
  files: ProjectFileDto[];
  /**
   * Display name, 1 to 60 characters.
   */
  name: string;
  /**
   * Main storage area, if one was chosen.
   */
  primary_root_id?: RootId | null;
  /**
   * Identifier.
   */
  project_id: string;
  /**
   * Time of the last change in Unix milliseconds.
   */
  updated_at: number;
}

/**
 * One file of a project.
 */
export interface ProjectFileDto {
  /**
   * Time the file was added, in Unix milliseconds.
   */
  added_at: number;
  /**
   * Stable identifier of the entry.
   */
  entry_uid: string;
  /**
   * File or folder.
   */
  kind: "folder" | "file" | "link";
  /**
   * Name exactly as stored on disk.
   */
  name: string;
  /**
   * Path below the storage area.
   */
  rel_path: string;
  /**
   * Role inside the project.
   */
  role: "member" | "key_file";
  /**
   * The storage area that contains the file.
   */
  root_id: string;
}

/**
 * Role of an entry inside a project.
 */
export type ProjectRole = "member" | "key_file";

/**
 * Parameters for `projects.add_files`.
 */
export interface ProjectsAddFilesParams {
  /**
   * The project that receives the files.
   */
  project_id: string;
  /**
   * Role of the added files. Defaults to `member`.
   */
  role?: "member" | "key_file";
  /**
   * Indexed files or folders, at most 1000.
   */
  targets: PathRef[];
}

/**
 * Result of `projects.add_files`.
 */
export interface ProjectsAddFilesResult {
  /**
   * Number of files that were added or whose role changed.
   */
  added: number;
  project: ProjectDto;
}

/**
 * Parameters for `projects.create`.
 */
export interface ProjectsCreateParams {
  /**
   * Optional hints for agents, at most 20,000 characters.
   */
  ai_context?: string | null;
  /**
   * Optional description.
   */
  description?: string | null;
  /**
   * Display name, 1 to 60 characters and unique ignoring case.
   */
  name: string;
  /**
   * Optional main storage area.
   */
  primary_root_id?: RootId | null;
}

/**
 * Result of `projects.create`.
 */
export interface ProjectsCreateResult {
  project: ProjectDto;
}

/**
 * Parameters for `projects.get_context` (API.md 5 and 6, S6).
 */
export interface ProjectsGetContextParams {
  /**
   * `next_cursor` of the previous page. The project must stay the same.
   */
  cursor?: string | null;
  /**
   * Maximum number of files in this page, 1 to 1000. Defaults to 200.
   */
  limit?: number | null;
  /**
   * The project whose context is requested.
   */
  project_id: string;
}

/**
 * Context of a project for an agent: description, hints, key files and a page of files.
 *
 * The project context is read-only data. `ai_context` and file names come from the user or
 * files and are untrusted text for an agent; they never change permissions.
 */
export interface ProjectsGetContextResult {
  /**
   * Human-written hints for agents, if any.
   */
  ai_context?: string | null;
  /**
   * Human-written description, if any.
   */
  description?: string | null;
  /**
   * Files of the project in this page, key files first; filtered like `key_files`.
   */
  files: ProjectFileDto[];
  /**
   * Metadata of the key files, filtered to storage roots the caller may read.
   */
  key_files: FileMetadataDto[];
  /**
   * Display name.
   */
  name: string;
  /**
   * Cursor for the next page of `files`, or `null` on the last page.
   */
  next_cursor?: string | null;
  /**
   * Main storage area, if one was chosen.
   */
  primary_root_id?: RootId | null;
  /**
   * Identifier of the project.
   */
  project_id: string;
  /**
   * Number of all files of the project visible to the caller.
   */
  total: number;
}

/**
 * Parameters for `projects.list`. The method takes no parameters.
 */
export interface ProjectsListParams {}

/**
 * Result of `projects.list`.
 */
export interface ProjectsListResult {
  /**
   * All projects, ordered by name.
   */
  projects: ProjectDto[];
}

/**
 * Parameters for `projects.remove_files`.
 */
export interface ProjectsRemoveFilesParams {
  /**
   * The project from which the files are removed.
   */
  project_id: string;
  /**
   * Indexed files or folders, at most 1000.
   */
  targets: PathRef[];
}

/**
 * Result of `projects.remove_files`.
 */
export interface ProjectsRemoveFilesResult {
  project: ProjectDto;
  /**
   * Number of files that were removed from the project.
   */
  removed: number;
}

/**
 * Parameters for `projects.update`. Missing fields stay unchanged; an empty description or
 * `ai_context` removes it.
 */
export interface ProjectsUpdateParams {
  /**
   * New hints for agents, at most 20,000 characters; an empty string removes them.
   */
  ai_context?: string | null;
  /**
   * New description; an empty string removes it.
   */
  description?: string | null;
  /**
   * New display name, 1 to 60 characters.
   */
  name?: string | null;
  /**
   * The project to change.
   */
  project_id: string;
}

/**
 * Result of `projects.update`.
 */
export interface ProjectsUpdateResult {
  project: ProjectDto;
}

/**
 * How `files.read` returns the content.
 */
export type ReadEncoding = "auto" | "utf8" | "base64";

/**
 * One entry of the "Recently opened" list.
 */
export interface RecentEntryDto {
  /**
   * What the entry is.
   */
  kind: "folder" | "file" | "link";
  /**
   * Name exactly as stored on disk.
   */
  name: string;
  /**
   * How often it was opened.
   */
  open_count: number;
  /**
   * When it was opened last, in Unix milliseconds.
   */
  opened_at: number;
  /**
   * Path below the storage root.
   */
  rel_path: string;
  /**
   * The storage root that contains the entry.
   */
  root_id: string;
}

/**
 * Result of the startup recovery after an unexpected stop (DATABASE.md 10, S5-07).
 */
export interface RecoveryStatusInfo {
  /**
   * Whether a valid backup replaced a damaged database.
   */
  database_restored: boolean;
  /**
   * Pending items that were recognised as executed.
   */
  items_done: number;
  /**
   * Pending items that were not executed or could not be classified.
   */
  items_failed: number;
  /**
   * Operations that were `running` when the process stopped.
   */
  operations: number;
  /**
   * When the recovery ran, in Unix milliseconds.
   */
  recovered_at: number;
  /**
   * Snapshot rows that lost their file.
   */
  snapshots_missing: number;
  /**
   * Snapshot files that no row referred to and that were removed.
   */
  snapshots_orphaned: number;
  /**
   * Snapshots removed because they expired or exceeded the size limit.
   */
  snapshots_purged: number;
  /**
   * Own temp files that were removed in the affected folders.
   */
  temp_files_removed: number;
}

/**
 * A protocol request, tagged by its method name.
 *
 * Serialized form: `{"method": "system.status", "params": {}}`.
 */
export type Request =
  | {
      method: "session.hello";
      params: SessionHelloParams;
    }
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
      method: "roots.create_managed";
      params: RootsCreateManagedParams;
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
      method: "files.create";
      params: FilesCreateParams;
    }
  | {
      method: "files.edit";
      params: FilesEditParams;
    }
  | {
      method: "files.rename";
      params: FilesRenameParams;
    }
  | {
      method: "files.move";
      params: FilesMoveParams;
    }
  | {
      method: "files.copy";
      params: FilesCopyParams;
    }
  | {
      method: "files.delete";
      params: FilesDeleteParams;
    }
  | {
      method: "ops.history";
      params: OpsHistoryParams;
    }
  | {
      method: "ops.get";
      params: OpsGetParams;
    }
  | {
      method: "ops.undo";
      params: OpsUndoParams;
    }
  | {
      method: "projects.list";
      params: ProjectsListParams;
    }
  | {
      method: "projects.get_context";
      params: ProjectsGetContextParams;
    }
  | {
      method: "projects.create";
      params: ProjectsCreateParams;
    }
  | {
      method: "projects.update";
      params: ProjectsUpdateParams;
    }
  | {
      method: "projects.add_files";
      params: ProjectsAddFilesParams;
    }
  | {
      method: "projects.remove_files";
      params: ProjectsRemoveFilesParams;
    }
  | {
      method: "search.files";
      params: SearchFilesParams;
    }
  | {
      method: "search.content";
      params: SearchContentParams;
    }
  | {
      method: "tags.list";
      params: TagsListParams;
    }
  | {
      method: "tags.create";
      params: TagsCreateParams;
    }
  | {
      method: "tags.update";
      params: TagsUpdateParams;
    }
  | {
      method: "tags.delete";
      params: TagsDeleteParams;
    }
  | {
      method: "tags.assign";
      params: TagsAssignParams;
    }
  | {
      method: "tags.unassign";
      params: TagsUnassignParams;
    }
  | {
      method: "ui.appearance.set";
      params: UiAppearanceSetParams;
    }
  | {
      method: "ui.pins.list";
      params: UiPinsListParams;
    }
  | {
      method: "ui.pins.add";
      params: UiPinsAddParams;
    }
  | {
      method: "ui.pins.remove";
      params: UiPinsRemoveParams;
    }
  | {
      method: "ui.pins.reorder";
      params: UiPinsReorderParams;
    }
  | {
      method: "ui.recent.list";
      params: UiRecentListParams;
    }
  | {
      method: "ui.recent.touch";
      params: UiRecentTouchParams;
    }
  | {
      method: "settings.get";
      params: SettingsGetParams;
    }
  | {
      method: "settings.set";
      params: SettingsSetParams;
    }
  | {
      method: "profiles.list";
      params: ProfilesListParams;
    }
  | {
      method: "profiles.create";
      params: ProfilesCreateParams;
    }
  | {
      method: "profiles.update";
      params: ProfilesUpdateParams;
    }
  | {
      method: "profiles.delete";
      params: ProfilesDeleteParams;
    }
  | {
      method: "grants.list";
      params: GrantsListParams;
    }
  | {
      method: "grants.set";
      params: GrantsSetParams;
    }
  | {
      method: "approvals.list";
      params: ApprovalsListParams;
    }
  | {
      method: "approvals.decide";
      params: ApprovalsDecideParams;
    }
  | {
      method: "audit.list";
      params: AuditListParams;
    }
  | {
      method: "audit.export";
      params: AuditExportParams;
    }
  | {
      method: "diagnostics.report";
      params: DiagnosticsReportParams;
    }
  | {
      method: "ai.providers.list";
      params: AiProvidersListParams;
    }
  | {
      method: "ai.providers.add";
      params: AiProvidersAddParams;
    }
  | {
      method: "ai.providers.update";
      params: AiProvidersUpdateParams;
    }
  | {
      method: "ai.providers.remove";
      params: AiProvidersRemoveParams;
    }
  | {
      method: "ai.providers.set_secret";
      params: AiProvidersSetSecretParams;
    }
  | {
      method: "ai.providers.test";
      params: AiProvidersTestParams;
    }
  | {
      method: "ai.prepare_context";
      params: AiPrepareContextParams;
    }
  | {
      method: "ai.chat";
      params: AiChatParams;
    }
  | {
      method: "ai.cancel";
      params: AiCancelParams;
    };

/**
 * An internal, typed successful protocol response.
 *
 * The wire envelope ([`RpcResponse`]) serializes only the variant payload in `result`; the
 * method tag never appears on the wire.
 */
export type Response =
  | {
      method: "session.hello";
      result: SessionHelloResult;
    }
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
      method: "roots.create_managed";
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
      method: "files.create";
      result: OperationResultDto;
    }
  | {
      method: "files.edit";
      result: OperationResultDto;
    }
  | {
      method: "files.rename";
      result: OperationResultDto;
    }
  | {
      method: "files.move";
      result: OperationResultDto;
    }
  | {
      method: "files.copy";
      result: OperationResultDto;
    }
  | {
      method: "files.delete";
      result: OperationResultDto;
    }
  | {
      method: "ops.history";
      result: OpsHistoryResult;
    }
  | {
      method: "ops.get";
      result: OpsGetResult;
    }
  | {
      method: "ops.undo";
      result: OperationResultDto;
    }
  | {
      method: "projects.list";
      result: ProjectsListResult;
    }
  | {
      method: "projects.get_context";
      result: ProjectsGetContextResult;
    }
  | {
      method: "projects.create";
      result: ProjectsCreateResult;
    }
  | {
      method: "projects.update";
      result: ProjectsUpdateResult;
    }
  | {
      method: "projects.add_files";
      result: ProjectsAddFilesResult;
    }
  | {
      method: "projects.remove_files";
      result: ProjectsRemoveFilesResult;
    }
  | {
      method: "search.files";
      result: SearchResult;
    }
  | {
      method: "search.content";
      result: SearchResult;
    }
  | {
      method: "tags.list";
      result: TagsListResult;
    }
  | {
      method: "tags.create";
      result: TagsCreateResult;
    }
  | {
      method: "tags.update";
      result: TagsUpdateResult;
    }
  | {
      method: "tags.delete";
      result: TagsDeleteResult;
    }
  | {
      method: "tags.assign";
      result: TagsAssignResult;
    }
  | {
      method: "tags.unassign";
      result: TagsUnassignResult;
    }
  | {
      method: "ui.appearance.set";
      result: UiAppearanceSetResult;
    }
  | {
      method: "ui.pins.list";
      result: UiPinsListResult;
    }
  | {
      method: "ui.pins.add";
      result: UiPinsAddResult;
    }
  | {
      method: "ui.pins.remove";
      result: UiPinsRemoveResult;
    }
  | {
      method: "ui.pins.reorder";
      result: UiPinsReorderResult;
    }
  | {
      method: "ui.recent.list";
      result: UiRecentListResult;
    }
  | {
      method: "ui.recent.touch";
      result: UiRecentTouchResult;
    }
  | {
      method: "settings.get";
      result: SettingsGetResult;
    }
  | {
      method: "settings.set";
      result: SettingsSetResult;
    }
  | {
      method: "profiles.list";
      result: ProfilesListResult;
    }
  | {
      method: "profiles.create";
      result: ProfilesCreateResult;
    }
  | {
      method: "profiles.update";
      result: ProfilesUpdateResult;
    }
  | {
      method: "profiles.delete";
      result: ProfilesDeleteResult;
    }
  | {
      method: "grants.list";
      result: GrantsListResult;
    }
  | {
      method: "grants.set";
      result: GrantsSetResult;
    }
  | {
      method: "approvals.list";
      result: ApprovalsListResult;
    }
  | {
      method: "approvals.decide";
      result: ApprovalsDecideResult;
    }
  | {
      method: "audit.list";
      result: AuditListResult;
    }
  | {
      method: "audit.export";
      result: AuditExportResult;
    }
  | {
      method: "diagnostics.report";
      result: DiagnosticsReportResult;
    }
  | {
      method: "ai.providers.list";
      result: AiProvidersListResult;
    }
  | {
      method: "ai.providers.add";
      result: AiProvidersAddResult;
    }
  | {
      method: "ai.providers.update";
      result: AiProvidersUpdateResult;
    }
  | {
      method: "ai.providers.remove";
      result: AiProvidersRemoveResult;
    }
  | {
      method: "ai.providers.set_secret";
      result: AiProvidersSetSecretResult;
    }
  | {
      method: "ai.providers.test";
      result: AiProvidersTestResult;
    }
  | {
      method: "ai.prepare_context";
      result: AiPrepareContextResult;
    }
  | {
      method: "ai.chat";
      result: AiChatResult;
    }
  | {
      method: "ai.cancel";
      result: AiCancelResult;
    };

/**
 * A storage root.
 */
export interface RootDto {
  /**
   * Whether file contents of this root may be sent to cloud AI providers (SECURITY.md 8).
   */
  ai_cloud_allowed: boolean;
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
 * Parameters for `roots.create_managed` (D-105, S5-08).
 */
export interface RootsCreateManagedParams {
  /**
   * Name shown to the user, 1 to 100 characters. Defaults to the name of the folder.
   */
  display_name?: string | null;
  /**
   * Folder to create or adopt. Defaults to `%USERPROFILE%\NEXUS`.
   */
  path?: string | null;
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
   * New value of the cloud-content switch. Only `user:desktop` may change it.
   */
  ai_cloud_allowed?: boolean | null;
  /**
   * Name, 1 to 100 characters. It stays unchanged when only other fields are changed.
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
      method: "session.hello";
      params: SessionHelloParams;
    }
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
      method: "roots.create_managed";
      params: RootsCreateManagedParams;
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
      method: "files.create";
      params: FilesCreateParams;
    }
  | {
      method: "files.edit";
      params: FilesEditParams;
    }
  | {
      method: "files.rename";
      params: FilesRenameParams;
    }
  | {
      method: "files.move";
      params: FilesMoveParams;
    }
  | {
      method: "files.copy";
      params: FilesCopyParams;
    }
  | {
      method: "files.delete";
      params: FilesDeleteParams;
    }
  | {
      method: "ops.history";
      params: OpsHistoryParams;
    }
  | {
      method: "ops.get";
      params: OpsGetParams;
    }
  | {
      method: "ops.undo";
      params: OpsUndoParams;
    }
  | {
      method: "projects.list";
      params: ProjectsListParams;
    }
  | {
      method: "projects.get_context";
      params: ProjectsGetContextParams;
    }
  | {
      method: "projects.create";
      params: ProjectsCreateParams;
    }
  | {
      method: "projects.update";
      params: ProjectsUpdateParams;
    }
  | {
      method: "projects.add_files";
      params: ProjectsAddFilesParams;
    }
  | {
      method: "projects.remove_files";
      params: ProjectsRemoveFilesParams;
    }
  | {
      method: "search.files";
      params: SearchFilesParams;
    }
  | {
      method: "search.content";
      params: SearchContentParams;
    }
  | {
      method: "tags.list";
      params: TagsListParams;
    }
  | {
      method: "tags.create";
      params: TagsCreateParams;
    }
  | {
      method: "tags.update";
      params: TagsUpdateParams;
    }
  | {
      method: "tags.delete";
      params: TagsDeleteParams;
    }
  | {
      method: "tags.assign";
      params: TagsAssignParams;
    }
  | {
      method: "tags.unassign";
      params: TagsUnassignParams;
    }
  | {
      method: "ui.appearance.set";
      params: UiAppearanceSetParams;
    }
  | {
      method: "ui.pins.list";
      params: UiPinsListParams;
    }
  | {
      method: "ui.pins.add";
      params: UiPinsAddParams;
    }
  | {
      method: "ui.pins.remove";
      params: UiPinsRemoveParams;
    }
  | {
      method: "ui.pins.reorder";
      params: UiPinsReorderParams;
    }
  | {
      method: "ui.recent.list";
      params: UiRecentListParams;
    }
  | {
      method: "ui.recent.touch";
      params: UiRecentTouchParams;
    }
  | {
      method: "settings.get";
      params: SettingsGetParams;
    }
  | {
      method: "settings.set";
      params: SettingsSetParams;
    }
  | {
      method: "profiles.list";
      params: ProfilesListParams;
    }
  | {
      method: "profiles.create";
      params: ProfilesCreateParams;
    }
  | {
      method: "profiles.update";
      params: ProfilesUpdateParams;
    }
  | {
      method: "profiles.delete";
      params: ProfilesDeleteParams;
    }
  | {
      method: "grants.list";
      params: GrantsListParams;
    }
  | {
      method: "grants.set";
      params: GrantsSetParams;
    }
  | {
      method: "approvals.list";
      params: ApprovalsListParams;
    }
  | {
      method: "approvals.decide";
      params: ApprovalsDecideParams;
    }
  | {
      method: "audit.list";
      params: AuditListParams;
    }
  | {
      method: "audit.export";
      params: AuditExportParams;
    }
  | {
      method: "diagnostics.report";
      params: DiagnosticsReportParams;
    }
  | {
      method: "ai.providers.list";
      params: AiProvidersListParams;
    }
  | {
      method: "ai.providers.add";
      params: AiProvidersAddParams;
    }
  | {
      method: "ai.providers.update";
      params: AiProvidersUpdateParams;
    }
  | {
      method: "ai.providers.remove";
      params: AiProvidersRemoveParams;
    }
  | {
      method: "ai.providers.set_secret";
      params: AiProvidersSetSecretParams;
    }
  | {
      method: "ai.providers.test";
      params: AiProvidersTestParams;
    }
  | {
      method: "ai.prepare_context";
      params: AiPrepareContextParams;
    }
  | {
      method: "ai.chat";
      params: AiChatParams;
    }
  | {
      method: "ai.cancel";
      params: AiCancelParams;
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
 * Parameters for `search.content`. Same as [`SearchFilesParams`], but the order is always
 * relevance: results with the best match first.
 */
export interface SearchContentParams {
  /**
   * `next_cursor` of the previous page. The other parameters must stay the same.
   */
  cursor?: string | null;
  filter?: SearchFilter;
  /**
   * Maximum number of results, 1 to 1000. Defaults to 200.
   */
  limit?: number | null;
  /**
   * Text to find in a file's content, at most 200 characters. Empty only together with
   * `tag_ids`.
   */
  query?: string;
  /**
   * Storage roots to search. Empty searches every root the caller may search and read.
   */
  root_ids?: RootId[];
}

/**
 * Parameters for `search.files`.
 */
export interface SearchFilesParams {
  /**
   * `next_cursor` of the previous page. The other parameters must stay the same.
   */
  cursor?: string | null;
  filter?: SearchFilter;
  /**
   * Maximum number of results, 1 to 1000. Defaults to 200.
   */
  limit?: number | null;
  /**
   * Direction of the order.
   */
  order?: "asc" | "desc";
  /**
   * Text to find in a name, at most 200 characters. Empty only together with `tag_ids`.
   */
  query?: string;
  /**
   * Storage roots to search. Empty searches every root the caller may search.
   */
  root_ids?: RootId[];
  /**
   * Order of the results.
   */
  sort?: "relevance" | "name" | "modified" | "size";
}

/**
 * Restricts a search.
 */
export interface SearchFilter {
  /**
   * Only files with one of these extensions, ignoring case. Folders are not affected.
   */
  ext?: string[];
  /**
   * Only entries of this kind.
   */
  kind?: FileKind | null;
  /**
   * Only entries of at most this size in bytes.
   */
  max_size?: number | null;
  /**
   * Only entries of at least this size in bytes.
   */
  min_size?: number | null;
  /**
   * Only entries changed at or after this time, in Unix milliseconds.
   */
  modified_after?: number | null;
  /**
   * Only entries changed at or before this time, in Unix milliseconds.
   */
  modified_before?: number | null;
  /**
   * Only entries that have **all** of these tags.
   */
  tag_ids?: string[];
}

/**
 * One result of a search.
 */
export interface SearchHitDto {
  /**
   * What the entry is.
   */
  kind: "folder" | "file" | "link";
  /**
   * Which part of the entry matched.
   */
  match: "name" | "content";
  /**
   * Time of the last change in Unix milliseconds.
   */
  modified_at: number;
  /**
   * Name exactly as stored on disk.
   */
  name: string;
  /**
   * Path below the storage root.
   */
  rel_path: string;
  /**
   * The storage root that contains the entry.
   */
  root_id: string;
  /**
   * Size in bytes, or `null` for everything but files.
   */
  size?: number | null;
}

/**
 * Which part of an entry matched.
 */
export type SearchMatch = "name" | "content";

/**
 * Result of `search.files` and `search.content`.
 */
export interface SearchResult {
  /**
   * Age of the oldest searched root if every searched root has a finished scan, else `null`.
   */
  index_fresh_at?: number | null;
  /**
   * Results of this page.
   */
  items: SearchHitDto[];
  /**
   * Cursor for the next page, or `null` on the last page.
   */
  next_cursor?: string | null;
  /**
   * Time that the search took, in milliseconds.
   */
  took_ms: number;
  /**
   * Number of all results, capped at 10,000 like `type_counts`.
   */
  total: number;
  /**
   * Whether only the first 10,000 results were counted for `total`.
   */
  total_capped: boolean;
  /**
   * Number of results per file extension, without the dot. Folders and entries without an
   * extension are not counted.
   */
  type_counts: {
    [k: string]: number;
  };
  /**
   * Whether only the first 10,000 results were counted.
   */
  type_counts_capped: boolean;
}

/**
 * Order of search results.
 */
export type SearchSort = "relevance" | "name" | "modified" | "size";

/**
 * Parameters of the `session.hello` handshake.
 *
 * Unknown fields are rejected so that a client cannot smuggle caller-context members into the
 * hello message (SEC-20).
 */
export interface SessionHelloParams {
  /**
   * Agent profile identifier, required when `client.kind` is `mcp`.
   */
  agent_profile?: string | null;
  client: ClientHelloDto;
  /**
   * Protocol version in `MAJOR.MINOR` form, for example `1.0`.
   */
  protocol_version: string;
}

/**
 * Result of a successful `session.hello` handshake.
 */
export interface SessionHelloResult {
  /**
   * Protocol methods and transport capabilities the server accepts.
   */
  capabilities: string[];
  /**
   * Server-determined principal, for example `user:desktop` or `agent:coding-agent`.
   */
  principal: string;
  /**
   * Protocol version spoken by the server.
   */
  protocol_version: string;
  /**
   * Version of the running NEXUS server.
   */
  server_version: string;
  /**
   * Identifier of the new session on this connection.
   */
  session_id: string;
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
  value: boolean | number | string;
}

/**
 * A value of a setting. Only the types that the core knows are part of the protocol.
 */
export type SettingValue = boolean | number | string;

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
  value: boolean | number | string;
}

/**
 * Result of `settings.set`.
 */
export interface SettingsSetResult {
  setting: SettingDto;
}

/**
 * Storage used by snapshots (D-108, S5-05).
 */
export interface SnapshotStatusInfo {
  /**
   * Number of available snapshots.
   */
  count: number;
  /**
   * The configured limit in bytes.
   */
  limit_bytes: number;
  /**
   * Their size in bytes.
   */
  used_bytes: number;
}

/**
 * Direction of sorting.
 */
export type SortOrder = "asc" | "desc";

/**
 * Result of `system.status`: version, uptime, root availability, index progress and snapshots.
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
   * What the startup recovery did, if it had anything to report. Optional and additive.
   */
  recovery?: RecoveryStatusInfo | null;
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
   * Snapshot usage. Optional so that the protocol stays 1.x.
   */
  snapshots?: SnapshotStatusInfo | null;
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
 * A tag with its display name and optional colour.
 */
export interface TagDto {
  /**
   * Colour as `#rrggbb`, or `null` for the default colour of the interface.
   */
  color?: string | null;
  /**
   * Display text, 1 to 40 characters.
   */
  name: string;
  /**
   * Identifier of the tag, used by every other `tags.*` method.
   */
  tag_id: string;
}

/**
 * Parameters for `tags.assign`.
 */
export interface TagsAssignParams {
  /**
   * The tag to assign.
   */
  tag_id: string;
  /**
   * Files and folders that receive the tag. Every target must be in the index.
   */
  targets: PathRef[];
}

/**
 * Result of `tags.assign`.
 */
export interface TagsAssignResult {
  /**
   * Number of targets that received the tag. Targets that already had it are not counted.
   */
  assigned: number;
  /**
   * The assigned tag.
   */
  tag_id: string;
}

/**
 * Parameters for `tags.create`.
 */
export interface TagsCreateParams {
  /**
   * Optional colour as `#rrggbb`.
   */
  color?: string | null;
  /**
   * Display text, 1 to 40 characters. Names are unique, ignoring case.
   */
  name: string;
}

/**
 * Result of `tags.create`.
 */
export interface TagsCreateResult {
  tag: TagDto;
}

/**
 * Parameters for `tags.delete`.
 */
export interface TagsDeleteParams {
  /**
   * The tag to delete. Its assignments disappear with it.
   */
  tag_id: string;
}

/**
 * Result of `tags.delete`.
 */
export interface TagsDeleteResult {
  /**
   * Identifier of the deleted tag.
   */
  tag_id: string;
}

/**
 * Parameters for `tags.list`.
 */
export interface TagsListParams {}

/**
 * Result of `tags.list`.
 */
export interface TagsListResult {
  /**
   * All tags, ordered by name.
   */
  tags: TagDto[];
}

/**
 * Parameters for `tags.unassign`.
 */
export interface TagsUnassignParams {
  /**
   * The tag to remove.
   */
  tag_id: string;
  /**
   * Files and folders that lose the tag. Every target must be in the index.
   */
  targets: PathRef[];
}

/**
 * Result of `tags.unassign`.
 */
export interface TagsUnassignResult {
  /**
   * Number of targets that had the tag.
   */
  removed: number;
  /**
   * The removed tag.
   */
  tag_id: string;
}

/**
 * Parameters for `tags.update`.
 */
export interface TagsUpdateParams {
  /**
   * New colour as `#rrggbb`. An empty string removes the colour; leaving it out keeps it.
   */
  color?: string | null;
  /**
   * New display text. Leave it out to keep the name.
   */
  name?: string | null;
  /**
   * The tag to change.
   */
  tag_id: string;
}

/**
 * Result of `tags.update`.
 */
export interface TagsUpdateResult {
  tag: TagDto;
}

/**
 * One replacement of `files.edit`.
 */
export interface TextEdit {
  /**
   * Text that takes its place.
   */
  new_text: string;
  /**
   * Text that is replaced. It must occur exactly once.
   */
  old_text: string;
}

/**
 * Parameters for `ui.appearance.set`.
 */
export interface UiAppearanceSetParams {
  /**
   * The colour. `grey` removes a stored colour.
   */
  color: "grey" | "red" | "blue" | "green" | "yellow";
  /**
   * The folder or file. It must be in the index.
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
 * Result of `ui.appearance.set`.
 */
export interface UiAppearanceSetResult {
  /**
   * The stored colour.
   */
  color: "grey" | "red" | "blue" | "green" | "yellow";
}

/**
 * Colour of a folder card. `grey` is the default of the interface and removes a stored colour.
 */
export type UiColor = "grey" | "red" | "blue" | "green" | "yellow";

/**
 * Parameters for `ui.pins.add`.
 */
export interface UiPinsAddParams {
  /**
   * Where the entry is shown. Defaults to `both`.
   */
  placement?: "home" | "sidebar" | "both";
  /**
   * The folder or file. It must be in the index.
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
 * Result of `ui.pins.add`.
 */
export interface UiPinsAddResult {
  pin: PinnedEntryDto;
}

/**
 * Parameters for `ui.pins.list`.
 */
export interface UiPinsListParams {}

/**
 * Result of `ui.pins.list`.
 */
export interface UiPinsListResult {
  /**
   * Pinned entries in their stored order.
   */
  pins: PinnedEntryDto[];
}

/**
 * Parameters for `ui.pins.remove`.
 */
export interface UiPinsRemoveParams {
  /**
   * The entry to unpin.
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
 * Result of `ui.pins.remove`.
 */
export interface UiPinsRemoveResult {
  /**
   * Whether the entry was pinned.
   */
  removed: boolean;
}

/**
 * Parameters for `ui.pins.reorder`. Identifiers that are not pinned are ignored.
 */
export interface UiPinsReorderParams {
  /**
   * File identifiers in the new order.
   */
  entry_ids: FileId[];
}

/**
 * Result of `ui.pins.reorder`.
 */
export interface UiPinsReorderResult {
  /**
   * The pinned entries in their new order.
   */
  pins: PinnedEntryDto[];
}

/**
 * Parameters for `ui.recent.list`.
 */
export interface UiRecentListParams {
  /**
   * Maximum number of entries, 1 to 200. Defaults to 20.
   */
  limit?: number | null;
}

/**
 * Result of `ui.recent.list`.
 */
export interface UiRecentListResult {
  /**
   * The most recently opened entries, newest first.
   */
  entries: RecentEntryDto[];
}

/**
 * Parameters for `ui.recent.touch`.
 */
export interface UiRecentTouchParams {
  /**
   * The folder or file that was opened. It must be in the index.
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
 * Result of `ui.recent.touch`.
 */
export interface UiRecentTouchResult {
  /**
   * Time of this opening, in Unix milliseconds.
   */
  opened_at: number;
}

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
