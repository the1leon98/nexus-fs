import type {
  AgentProfileDto,
  AiContextFileDto,
  AiContextFileRef,
  AiMissingKey,
  AiPrepareContextResult,
  AiProviderDto,
  AiSkippedFileDto,
  ApprovalDto,
  ApprovalPreviewDto,
  AuditEventDto,
  AuditEventTypeDto,
  Event,
  FileEntryDto,
  GrantDto,
  GrantModeDto,
  OperationDetailDto,
  OperationItemDetailDto,
  OperationKindDto,
  OperationResultDto,
  OperationStatusDto,
  OperationSummaryDto,
  PermissionDto,
  PinnedEntryDto,
  ProfilesListResult,
  ProjectDto,
  ProjectFileDto,
  ProjectRole,
  RecentEntryDto,
  RpcRequest,
  RootDto,
  SearchFilter,
  SearchHitDto,
  SearchResult,
  TagDto,
  UiColor,
} from "../generated/protocol";
import systemStatus from "../../e2e/fixtures/system-status.json";
import rootsFixture from "../../e2e/fixtures/roots-list.json";
import filesFixture from "../../e2e/fixtures/files-list.json";
import fileContentsFixture from "../../e2e/fixtures/file-contents.json";
import fileBinaryFixture from "../../e2e/fixtures/file-binary.json";
import uiDataFixture from "../../e2e/fixtures/ui-data.json";
import opsHistoryFixture from "../../e2e/fixtures/ops-history.json";
import eventSchedule from "../../e2e/fixtures/events.json";
import agentsFixtureJson from "../../e2e/fixtures/agents.json";

/**
 * Fixture-backed stand-in for the Tauri command `nexus_call`.
 *
 * Playwright drives the real React app in a browser, where the Tauri command does not exist. When
 * the Vite dev server runs with `VITE_NEXUS_MOCK=1` (see `playwright.config.ts`), `nexus.ts` sends
 * its envelopes here instead. The fixtures mirror the response shapes of the core; `roots.add`
 * keeps the added root in memory for the rest of the browser session so the sidebar test is real.
 *
 * `nexus.ts` loads this module with a dynamic `import()` behind the build-time switch, so Rollup
 * drops the module and the fixtures from a production build (enforced by
 * `scripts/check-mock-bundle.mjs`).
 */
export const isMockTransportEnabled = import.meta.env.VITE_NEXUS_MOCK === "1";

/** Folder returned by the mocked host dialog so Playwright can test adding a root. */
export const MOCK_FOLDER_PATH = "D:\\NEXUS Demo\\New Storage";

const fixtures: Readonly<Record<string, unknown>> = {
  "system.status": systemStatus,
};

const baseRoots = (rootsFixture as { roots: RootDto[] }).roots;
const listings = (filesFixture as { listings: Record<string, FileEntryDto[]> }).listings;

/**
 * Fixture folder with many files for the Strg+A test (`?mock-bulk-files=1200`, S6-00).
 *
 * The Explorer pages through such a folder like the real core, so a test can prove that Ctrl+A
 * counts the whole folder without loading the rest of the listing.
 */
const bulkFileCount = Number(
  new URLSearchParams(typeof window === "undefined" ? "" : window.location.search).get(
    "mock-bulk-files",
  ) ?? "",
);
if (Number.isInteger(bulkFileCount) && bulkFileCount > 0) {
  listings[""] = Array.from({ length: bulkFileCount }, (_, index) => {
    const name = `bulk-${String(index).padStart(4, "0")}.txt`;
    return {
      name,
      rel_path: name,
      kind: "file" as const,
      size: 1024,
      created_at: 1796000000000 + index,
      modified_at: 1796500000000 + index,
      hidden: false,
      read_only: false,
    };
  });
}
const fileContents = fileContentsFixture as Readonly<Record<string, string>>;
const fileBinary = fileBinaryFixture as Readonly<Record<string, string>>;
const demoRootId = baseRoots[0]?.root_id ?? "root-demo-projects";

interface UiFixture {
  readonly tags: TagDto[];
  readonly assignments: Readonly<Record<string, readonly string[]>>;
  readonly colors: Readonly<Record<string, UiColor>>;
  readonly pins: readonly PinnedEntryDto[];
  readonly recent: readonly (Omit<RecentEntryDto, "opened_at"> & { readonly minutes_ago: number })[];
}

const uiFixture = uiDataFixture as UiFixture;
let tags: TagDto[] = [...uiFixture.tags];
const tagAssignments = new Map<string, string[]>(
  Object.entries(uiFixture.assignments).map(([relPath, ids]) => [relPath, [...ids]]),
);
const folderColors = new Map<string, UiColor>(Object.entries(uiFixture.colors));
let pins: PinnedEntryDto[] = [...uiFixture.pins];
let recent: RecentEntryDto[] = uiFixture.recent.map((entry) => ({
  root_id: entry.root_id,
  rel_path: entry.rel_path,
  name: entry.name,
  kind: entry.kind,
  open_count: entry.open_count,
  opened_at: Date.now() - entry.minutes_ago * 60_000,
}));
let nextTagNumber = 1;
let displayName = "";
let projects: ProjectDto[] = [];
let nextProjectNumber = 1;

interface ApprovalFixture {
  readonly approval_id: string;
  readonly op_id: string;
  readonly requested_by: string;
  readonly risk: ApprovalDto["risk"];
  readonly minutes_ago: number;
  readonly preview: ApprovalPreviewDto;
}

interface AuditFixture {
  readonly event_id: number;
  readonly minutes_ago: number;
  readonly principal: string;
  readonly event_type: AuditEventTypeDto;
  readonly target?: string;
  readonly op_id?: string;
  readonly details?: Record<string, unknown>;
}

const agentsFixture = agentsFixtureJson as unknown as {
  readonly profiles: readonly AgentProfileDto[];
  readonly grants: readonly GrantDto[];
  readonly approvals: readonly ApprovalFixture[];
  readonly audit: readonly AuditFixture[];
};

const approvalEventEnabled =
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).has("mock-approval-event");

function approvalFromFixture(entry: ApprovalFixture, suffix = ""): ApprovalDto {
  const createdAt = Date.now() - entry.minutes_ago * 60_000;
  return {
    approval_id: `${entry.approval_id}${suffix}`,
    op_id: `${entry.op_id}${suffix}`,
    requested_by: entry.requested_by,
    risk: entry.risk,
    preview: entry.preview,
    status: "pending",
    expires_at: createdAt + 24 * 60 * 60 * 1000,
    created_at: createdAt,
  };
}

let profiles: AgentProfileDto[] = agentsFixture.profiles.map((profile) => ({
  ...profile,
}));
let grants: GrantDto[] = agentsFixture.grants.map((grant) => ({ ...grant }));
let approvals: Array<ApprovalDto & { readonly fixtureOpId: string }> =
  approvalEventEnabled
    ? []
    : agentsFixture.approvals.map((entry) => ({
        ...approvalFromFixture(entry),
        fixtureOpId: entry.op_id,
      }));
let liveApprovalAdded = false;

const auditEvents: AuditEventDto[] = agentsFixture.audit
  .map((entry) => ({
    event_id: entry.event_id,
    ts: Date.now() - entry.minutes_ago * 60_000,
    principal: entry.principal,
    event_type: entry.event_type,
    ...(entry.op_id === undefined ? {} : { op_id: entry.op_id }),
    ...(entry.target === undefined ? {} : { target: entry.target }),
    ...(entry.details === undefined ? {} : { details: entry.details }),
  }))
  .sort((left, right) => right.event_id - left.event_id);

interface OperationFixture {
  readonly op_id: string;
  readonly kind: OperationKindDto;
  readonly status: OperationStatusDto;
  readonly summary: string;
  readonly principal: string;
  readonly root_id: string;
  readonly minutes_ago: number;
  readonly error_code?: string | null;
  readonly items: readonly OperationItemDetailDto[];
}

interface MockOperation {
  summary: OperationSummaryDto;
  detail: OperationDetailDto;
  /** Reverses the in-memory change for `ops.undo`; absent for the demo history. */
  undo?: () => void;
}

const operationFixture = opsHistoryFixture as { operations: readonly OperationFixture[] };
let operations: MockOperation[] = operationFixture.operations.map((entry) => {
  const createdAt = Date.now() - entry.minutes_ago * 60_000;
  const items: OperationItemDetailDto[] = entry.items.map((item) => ({ ...item }));
  return {
    summary: {
      op_id: entry.op_id,
      kind: entry.kind,
      status: entry.status,
      summary: entry.summary,
      principal: entry.principal,
      root_id: entry.root_id,
      created_at: createdAt,
      started_at: createdAt,
      finished_at: createdAt + 400,
      error_code: entry.error_code ?? null,
      undo_of: null,
      undone_by: null,
    },
    detail: {
      op_id: entry.op_id,
      kind: entry.kind,
      status: entry.status,
      summary: entry.summary,
      principal: entry.principal,
      root_id: entry.root_id,
      created_at: createdAt,
      started_at: createdAt,
      finished_at: createdAt + 400,
      error_code: entry.error_code ?? null,
      undo_of: null,
      undone_by: null,
      items,
    },
  };
});
let nextOperationNumber = operationFixture.operations.length + 1;

class MockRpcError extends Error {
  readonly code: string;
  readonly details?: Record<string, unknown>;

  constructor(code: string, message: string, details?: Record<string, unknown>) {
    super(message);
    this.code = code;
    this.details = details;
  }
}

function mockErrorEnvelope(id: RpcRequest["id"], error: unknown): unknown {
  const code = error instanceof MockRpcError ? error.code : "INTERNAL";
  const message =
    error instanceof Error && error.message.length > 0
      ? error.message
      : "The fixture could not complete the change.";
  const details = error instanceof MockRpcError ? error.details : undefined;
  return {
    jsonrpc: "2.0",
    id,
    error: {
      code: -32602,
      message,
      data: { nexus_code: code, retryable: false, ...(details === undefined ? {} : { details }) },
    },
  };
}

/**
 * The timed event script only runs when the Playwright page asks for it with `?mock-events=1`
 * and the dev server was started with `VITE_NEXUS_MOCK_EVENTS=1`. Other mocked tests keep the
 * quiet fixture state they assert on.
 */
const eventsEnabled =
  import.meta.env.VITE_NEXUS_MOCK_EVENTS === "1" &&
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).has("mock-events");

/** The offline event is opt-in so screenshots keep the normal online state. */
const offlineEnabled =
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).has("mock-offline");

type MockEventListener = (event: Event) => void;

const eventListeners = new Set<MockEventListener>();
let eventsScheduled = false;

function addFixtureFile(folder: string, entry: FileEntryDto): void {
  const current = listings[folder] ?? [];
  if (current.some((item) => item.rel_path === entry.rel_path)) {
    return;
  }
  listings[folder] = [...current, entry];
}

function scheduleMockEvents(): void {
  if (eventsScheduled) {
    return;
  }
  eventsScheduled = true;
  for (const step of eventSchedule.events) {
    setTimeout(() => {
      if (step.add_file !== undefined) {
        addFixtureFile(step.add_file.folder, step.add_file.entry as unknown as FileEntryDto);
      }
      const event = step.event as unknown as Event;
      if (event.event === "root.status_changed" && !offlineEnabled) {
        return;
      }
      for (const listener of eventListeners) {
        listener(event);
      }
    }, step.delay_ms);
  }
}

/**
 * Registers for the timed fixture events and returns the unlisten function.
 *
 * The script starts with the first subscriber so the first event cannot run before React mounted
 * and opened the channel.
 */
export function mockListenEvents(listener: MockEventListener): () => void {
  eventListeners.add(listener);
  if (eventsEnabled) {
    scheduleMockEvents();
  }
  if (approvalEventEnabled && !liveApprovalAdded) {
    liveApprovalAdded = true;
    const template = agentsFixture.approvals[0];
    if (template !== undefined) {
      setTimeout(() => {
        const approval = {
          ...approvalFromFixture(template, "-live"),
          fixtureOpId: `${template.op_id}-live`,
        };
        approvals = [...approvals, approval];
        const event: Event = {
          event: "approval.created",
          approval_id: approval.approval_id,
          op_id: approval.op_id,
          requested_by: approval.requested_by,
          risk: approval.risk,
          expires_at: approval.expires_at,
        };
        for (const target of eventListeners) {
          target(event);
        }
      }, 150);
    }
  }
  return () => {
    eventListeners.delete(listener);
  };
}

/** Personal folders and Windows drive reported by the mocked host. */
export const MOCK_WINDOWS_FOLDERS = {
  folders: [
    { kind: "desktop" as const, path: "C:\\Users\\tester\\Desktop" },
    { kind: "documents" as const, path: "C:\\Users\\tester\\Documents" },
    { kind: "downloads" as const, path: "C:\\Users\\tester\\Downloads" },
  ],
  system_drive: "C:",
};

/** A managed folder path returned by the mocked `roots.create_managed`. */
export const MOCK_MANAGED_PATH = "C:\\Users\\tester\\NEXUS";

let roots: RootDto[] = new URLSearchParams(
  typeof window === "undefined" ? "" : window.location.search,
).has("mock-no-roots")
  ? []
  : [...baseRoots];
let addedRoots = 0;

function result(id: RpcRequest["id"], payload: unknown): unknown {
  return { jsonrpc: "2.0", id, result: payload };
}

function error(id: RpcRequest["id"], message: string): unknown {
  return {
    jsonrpc: "2.0",
    id,
    error: {
      code: -32601,
      message,
      data: { nexus_code: "INVALID_ARGUMENT", retryable: false },
    },
  };
}

function displayNameFor(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

function projectFile(target: MockTarget, role: ProjectRole): ProjectFileDto {
  const relPath = targetRelPath(target);
  const entry = relPath === null ? undefined : findEntry(relPath);
  if (relPath === null || entry === undefined) {
    throw new MockRpcError("NOT_FOUND", "The entry is not in the index", {
      reason: "not_indexed",
    });
  }
  return {
    entry_uid: entry.uid ?? `entry-${relPath}`,
    root_id: demoRootId,
    rel_path: relPath,
    name: entry.name,
    kind: entry.kind,
    role,
    added_at: Date.now(),
  };
}

function findProject(projectId: string): ProjectDto {
  const project = projects.find((entry) => entry.project_id === projectId);
  if (project === undefined) {
    throw new MockRpcError("NOT_FOUND", "The project does not exist", {
      reason: "unknown_project",
    });
  }
  return project;
}

function findEntry(relPath: string): FileEntryDto | undefined {
  for (const entries of Object.values(listings)) {
    const match = entries.find((entry) => entry.rel_path === relPath);
    if (match !== undefined) {
      return match;
    }
  }
  return undefined;
}

function tagsFor(relPath: string): TagDto[] {
  const ids = tagAssignments.get(relPath) ?? [];
  return ids
    .map((tagId) => tags.find((tag) => tag.tag_id === tagId))
    .filter((tag): tag is TagDto => tag !== undefined);
}

function enrich(entry: FileEntryDto): FileEntryDto {
  return {
    ...entry,
    color: folderColors.get(entry.rel_path) ?? null,
    tags: tagsFor(entry.rel_path),
  };
}

function listFolder(
  relPath: string,
  filter?: { readonly kind?: "folder" | "file" | "link" | null; readonly ext?: string[] },
  limit?: number | null,
  cursor?: string | null,
): unknown {
  let items = listings[relPath] ?? [];
  if (filter?.kind !== undefined && filter.kind !== null) {
    items = items.filter((entry) => entry.kind === filter.kind);
  }
  if (filter?.ext !== undefined && filter.ext.length > 0) {
    const extensions = filter.ext.map((value) => value.toLowerCase());
    items = items.filter(
      (entry) => entry.kind === "folder" || extensions.includes(extensionOf(entry.name)),
    );
  }
  const folders = items.filter((entry) => entry.kind === "folder").length;
  const files = items.filter((entry) => entry.kind !== "folder").length;
  // The real core pages with a cursor; `null` means that the page is the last one.
  const start = cursor === undefined || cursor === null ? 0 : Number(cursor) || 0;
  const pageSize = limit === undefined || limit === null ? items.length : Math.min(limit, 1000);
  const page = items.slice(start, start + pageSize);
  return {
    items: page.map(enrich),
    folders,
    files,
    next_cursor: start + page.length < items.length ? String(start + page.length) : null,
    index_fresh_at: null,
    skipped: 0,
  };
}

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

function hasAllTags(entry: FileEntryDto, tagIds: readonly string[]): boolean {
  const assigned = tagAssignments.get(entry.rel_path) ?? [];
  return tagIds.every((tagId) => assigned.includes(tagId));
}

function passesFilter(entry: FileEntryDto, filter: SearchFilter | undefined): boolean {
  if (filter === undefined) {
    return true;
  }
  if (filter.kind !== undefined && filter.kind !== null && entry.kind !== filter.kind) {
    return false;
  }
  if (filter.ext !== undefined && filter.ext.length > 0 && entry.kind === "file") {
    if (!filter.ext.map((value) => value.toLowerCase()).includes(extensionOf(entry.name))) {
      return false;
    }
  }
  if (filter.tag_ids !== undefined && filter.tag_ids.length > 0 && !hasAllTags(entry, filter.tag_ids)) {
    return false;
  }
  if (filter.modified_after !== undefined && filter.modified_after !== null) {
    if (entry.modified_at < filter.modified_after) {
      return false;
    }
  }
  if (filter.modified_before !== undefined && filter.modified_before !== null) {
    if (entry.modified_at > filter.modified_before) {
      return false;
    }
  }
  if (filter.min_size !== undefined && filter.min_size !== null) {
    if ((entry.size ?? 0) < filter.min_size) {
      return false;
    }
  }
  if (filter.max_size !== undefined && filter.max_size !== null) {
    if (entry.size === null || entry.size === undefined || entry.size > filter.max_size) {
      return false;
    }
  }
  return true;
}

interface MockSearchParams {
  readonly query?: string;
  readonly filter?: SearchFilter;
  readonly root_ids?: readonly string[];
  readonly limit?: number | null;
  readonly sort?: "relevance" | "name" | "modified" | "size";
  readonly order?: "asc" | "desc";
}

function allEntries(): FileEntryDto[] {
  const seen = new Set<string>();
  const entries: FileEntryDto[] = [];
  for (const group of Object.values(listings)) {
    for (const entry of group) {
      if (!seen.has(entry.rel_path)) {
        seen.add(entry.rel_path);
        entries.push(entry);
      }
    }
  }
  return entries;
}

function searchResult(match: SearchHitDto["match"], params: MockSearchParams): SearchResult {
  const query = (params.query ?? "").trim().toLowerCase();
  const roles = params.root_ids;
  const searchesDemoRoot = roles === undefined || roles.length === 0 || roles.includes(demoRootId);
  if (!searchesDemoRoot) {
    return {
      items: [],
      next_cursor: null,
      type_counts: {},
      type_counts_capped: false,
      total: 0,
      total_capped: false,
      took_ms: 40,
      index_fresh_at: 1796544000000,
    };
  }

  const taggedOnly = query.length === 0 && (params.filter?.tag_ids?.length ?? 0) > 0;
  const hits: SearchHitDto[] = [];
  for (const entry of allEntries()) {
    if (!passesFilter(entry, params.filter)) {
      continue;
    }
    const content = fileContents[entry.rel_path]?.toLocaleLowerCase("en") ?? "";
    const matched = taggedOnly
      ? true
      : match === "name"
        ? entry.name.toLocaleLowerCase("en").includes(query)
        : entry.kind === "file" && content.includes(query);
    if (!matched) {
      continue;
    }
    hits.push({
      root_id: demoRootId,
      rel_path: entry.rel_path,
      name: entry.name,
      kind: entry.kind,
      size: entry.size ?? null,
      modified_at: entry.modified_at,
      match,
    });
  }

  const direction = params.order === "asc" ? 1 : -1;
  const sort = params.sort ?? "relevance";
  hits.sort((a, b) => {
    if (sort === "name") {
      return direction * a.name.localeCompare(b.name, "en", { sensitivity: "base" });
    }
    if (sort === "size") {
      return direction * ((a.size ?? 0) - (b.size ?? 0));
    }
    if (sort === "modified") {
      return direction * (a.modified_at - b.modified_at);
    }
    return b.modified_at - a.modified_at || a.name.localeCompare(b.name, "en");
  });

  const typeCounts: Record<string, number> = {};
  for (const hit of hits) {
    if (hit.kind !== "file") {
      continue;
    }
    const extension = extensionOf(hit.name);
    if (extension.length > 0) {
      typeCounts[extension] = (typeCounts[extension] ?? 0) + 1;
    }
  }

  const limit = Math.min(Math.max(params.limit ?? 200, 1), 1000);
  return {
    items: hits.slice(0, limit),
    next_cursor: hits.length > limit ? "fixture-cursor" : null,
    type_counts: typeCounts,
    type_counts_capped: false,
    total: hits.length,
    total_capped: false,
    took_ms: 40,
    index_fresh_at: 1796544000000,
  };
}

function toBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (const byte of bytes) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary);
}

function contentFor(relPath: string): string | undefined {
  const direct = fileContents[relPath];
  if (direct !== undefined) {
    return direct;
  }
  // Some fixtures are keyed by the file name only; nested files still get content.
  const cut = relPath.lastIndexOf("\\");
  return cut < 0 ? undefined : fileContents[relPath.slice(cut + 1)];
}

function readFile(
  relPath: string,
  offset: number,
  maxBytes: number,
  encoding: string | undefined,
): unknown {
  if (encoding === "base64") {
    // A real Base64 fixture is used where the image itself matters; text fixtures are encoded.
    const binary = fileBinary[relPath];
    if (binary !== undefined) {
      return {
        content: binary,
        encoding: "base64",
        hash: null,
        next_offset: Math.ceil((binary.length * 3) / 4),
        total_size: Math.ceil((binary.length * 3) / 4),
        truncated: false,
      };
    }
    const text = contentFor(relPath);
    if (text === undefined) {
      return null;
    }
    return {
      content: toBase64(text),
      encoding: "base64",
      hash: null,
      next_offset: text.length,
      total_size: text.length,
      truncated: false,
    };
  }
  const full = contentFor(relPath);
  if (full === undefined) {
    return null;
  }
  const end = Math.min(full.length, offset + maxBytes);
  const content = full.slice(offset, end);
  return {
    content,
    encoding: "utf8",
    hash: null,
    next_offset: end,
    total_size: full.length,
    truncated: end < full.length,
  };
}

type MockTarget =
  | { readonly root_id: string; readonly rel_path: string }
  | { readonly path: string }
  | { readonly file_id: string };

function targetRelPath(target: MockTarget): string | null {
  return "rel_path" in target ? target.rel_path : null;
}

function targetPin(target: MockTarget, placement: "home" | "sidebar" | "both"): PinnedEntryDto | null {
  const relPath = targetRelPath(target);
  const entry = relPath === null ? undefined : findEntry(relPath);
  if (relPath === null || entry === undefined) {
    return null;
  }
  return {
    root_id: demoRootId,
    rel_path: relPath,
    name: entry.name,
    kind: entry.kind,
    placement,
  };
}

function touchRecentEntry(target: MockTarget): number | null {
  const relPath = targetRelPath(target);
  const entry = relPath === null ? undefined : findEntry(relPath);
  if (relPath === null || entry === undefined) {
    return null;
  }
  const openedAt = Date.now();
  const existing = recent.find((item) => item.rel_path === relPath);
  if (existing === undefined) {
    recent = [
      {
        root_id: demoRootId,
        rel_path: relPath,
        name: entry.name,
        kind: entry.kind,
        open_count: 1,
        opened_at: openedAt,
      },
      ...recent,
    ];
  } else {
    recent = [
      { ...existing, open_count: existing.open_count + 1, opened_at: openedAt },
      ...recent.filter((item) => item.rel_path !== relPath),
    ];
  }
  return openedAt;
}

function validTagColor(color: string | null | undefined): boolean {
  return color === undefined || color === null || color === "" || /^#[0-9a-fA-F]{6}$/.test(color);
}

function changeTags(tagId: string, targets: readonly MockTarget[], assign: boolean): number {
  let changed = 0;
  for (const target of targets) {
    const relPath = targetRelPath(target);
    if (relPath === null || findEntry(relPath) === undefined) {
      continue;
    }
    const current = tagAssignments.get(relPath) ?? [];
    if (assign && !current.includes(tagId)) {
      tagAssignments.set(relPath, [...current, tagId]);
      changed += 1;
    } else if (!assign && current.includes(tagId)) {
      tagAssignments.set(
        relPath,
        current.filter((id) => id !== tagId),
      );
      changed += 1;
    }
  }
  return changed;
}

function getMetadata(rootId: string, relPath: string): unknown | null {
  const root = roots.find((entry) => entry.root_id === rootId);
  const entry = findEntry(relPath);
  if (root === undefined || entry === undefined) {
    return null;
  }
  return {
    entry: enrich(entry),
    path: relPath.length === 0 ? root.path : `${root.path}\\${relPath}`,
    root_id: root.root_id,
    link_count: 1,
    content_hash: null,
  };
}

function addRoot(path: string, displayName?: string | null): RootDto {
  addedRoots += 1;
  return {
    root_id: `root-added-${addedRoots}`,
    kind: "native",
    display_name: displayName ?? displayNameFor(path),
    path,
    volume_label: "NEXUS Demo",
    fs_type: "NTFS",
    status: "online",
    free_bytes: 107374182400,
    total_bytes: 512110190592,
    ai_cloud_allowed: false,
    created_at: 1796544000000,
  };
}

function createManagedRoot(): RootDto {
  addedRoots += 1;
  return {
    root_id: `root-managed-${addedRoots}`,
    kind: "managed",
    display_name: "NEXUS",
    path: MOCK_MANAGED_PATH,
    volume_label: "Windows",
    fs_type: "NTFS",
    status: "online",
    free_bytes: 107374182400,
    total_bytes: 512110190592,
    ai_cloud_allowed: false,
    created_at: 1796544000000,
  };
}

// ---- File actions against the in-memory fixture (S5-10) --------------------------------

function parentOf(relPath: string): string {
  const cut = relPath.lastIndexOf("\\");
  return cut < 0 ? "" : relPath.slice(0, cut);
}

function nameOf(relPath: string): string {
  return relPath.slice(relPath.lastIndexOf("\\") + 1);
}

function joinRelative(folder: string, name: string): string {
  return folder.length === 0 ? name : `${folder}\\${name}`;
}

function absoluteFor(relPath: string): string {
  return `${baseRoots[0]?.path ?? "D:\\NEXUS Demo\\Projects"}\\${relPath}`;
}

function withoutExtension(name: string): { stem: string; extension: string } {
  const dot = name.lastIndexOf(".");
  return dot > 0
    ? { stem: name.slice(0, dot), extension: name.slice(dot) }
    : { stem: name, extension: "" };
}

function numberedName(name: string, number: number): string {
  const { stem, extension } = withoutExtension(name);
  return `${stem} (${number})${extension}`;
}

function ensureFolderList(folder: string): FileEntryDto[] {
  listings[folder] ??= [];
  return listings[folder];
}

function entryAt(relPath: string): FileEntryDto | undefined {
  return (listings[parentOf(relPath)] ?? []).find(
    (entry) => entry.rel_path.toLowerCase() === relPath.toLowerCase(),
  );
}

function createEntry(rawRelPath: string, kind: "file" | "folder"): FileEntryDto {
  const now = Date.now();
  return {
    name: nameOf(rawRelPath),
    rel_path: rawRelPath,
    kind,
    size: kind === "file" ? 0 : null,
    created_at: now,
    modified_at: now,
    hidden: false,
    read_only: false,
  };
}

function chooseDestination(
  folder: string,
  name: string,
  isFolder: boolean,
  policy: "fail" | "rename" | "replace",
  used: readonly string[],
): string {
  const taken = (candidate: string): boolean =>
    used.some((other) => other.toLowerCase() === candidate.toLowerCase()) ||
    ensureFolderList(folder).some(
      (entry) => entry.name.toLowerCase() === candidate.toLowerCase(),
    );
  if (!taken(name)) {
    return name;
  }
  if (policy === "fail") {
    throw new MockRpcError("ALREADY_EXISTS", "The target already exists");
  }
  if (policy === "rename") {
    for (let number = 2; number <= 1000; number += 1) {
      const candidate = numberedName(name, number);
      if (!taken(candidate)) {
        return candidate;
      }
    }
    throw new MockRpcError("ALREADY_EXISTS", "No free name was found");
  }
  const existing = ensureFolderList(folder).find(
    (entry) => entry.name.toLowerCase() === name.toLowerCase(),
  );
  if (isFolder || existing?.kind === "folder") {
    throw new MockRpcError(
      "NOT_SUPPORTED",
      "Only a file can replace another file",
    );
  }
  return name;
}

function removeEntry(relPath: string): FileEntryDto {
  const parent = parentOf(relPath);
  const list = ensureFolderList(parent);
  const entry = list.find(
    (candidate) => candidate.rel_path.toLowerCase() === relPath.toLowerCase(),
  );
  if (entry === undefined) {
    throw new MockRpcError("NOT_FOUND", "The entry no longer exists");
  }
  listings[parent] = list.filter((candidate) => candidate !== entry);
  const prefix = `${relPath.toLowerCase()}\\`;
  for (const key of Object.keys(listings)) {
    if (key.toLowerCase().startsWith(prefix)) {
      delete listings[key];
    }
  }
  return entry;
}

function removeQuietly(relPath: string): void {
  try {
    removeEntry(relPath);
  } catch {
    // Already gone, exactly like an entry that the user removed in the meantime.
  }
}

function moveUiKeys(oldRelPath: string, newRelPath: string): void {
  const prefix = `${oldRelPath.toLowerCase()}\\`;
  const adjust = (key: string): string => newRelPath + key.slice(oldRelPath.length);
  const affected = (key: string): boolean =>
    key.toLowerCase() === oldRelPath.toLowerCase() ||
    key.toLowerCase().startsWith(prefix);
  for (const [key, value] of [...tagAssignments]) {
    if (affected(key)) {
      tagAssignments.delete(key);
      tagAssignments.set(adjust(key), value);
    }
  }
  for (const [key, value] of [...folderColors]) {
    if (affected(key)) {
      folderColors.delete(key);
      folderColors.set(adjust(key), value);
    }
  }
}

function copySubtree(sourceRelPath: string, destRelPath: string): void {
  const prefix = sourceRelPath.toLowerCase();
  const keys = Object.keys(listings).filter((key) => {
    const lower = key.toLowerCase();
    return lower === prefix || lower.startsWith(`${prefix}\\`);
  });
  for (const key of keys) {
    const targetKey = destRelPath + key.slice(sourceRelPath.length);
    listings[targetKey] = (listings[key] ?? []).map((entry) => ({
      ...entry,
      rel_path: destRelPath + entry.rel_path.slice(sourceRelPath.length),
    }));
  }
}

function moveSubtree(sourceRelPath: string, destRelPath: string): void {
  copySubtree(sourceRelPath, destRelPath);
  removeEntry(sourceRelPath);
  moveUiKeys(sourceRelPath, destRelPath);
}

function recordOperation(
  kind: OperationKindDto,
  summary: string,
  items: readonly OperationItemDetailDto[],
  undo: (() => void) | undefined,
  status: OperationStatusDto = "succeeded",
  errorCode: string | null = null,
): OperationResultDto {
  const now = Date.now();
  const opId = `op-mock-${nextOperationNumber}`;
  nextOperationNumber += 1;
  const summaryDto: OperationSummaryDto = {
    op_id: opId,
    kind,
    status,
    summary,
    principal: "user:desktop",
    root_id: demoRootId,
    created_at: now,
    started_at: now,
    finished_at: now + 200,
    error_code: errorCode,
    undo_of: null,
    undone_by: null,
  };
  const detail: OperationDetailDto = {
    ...summaryDto,
    items: items.map((item) => ({ ...item })),
  };
  operations = [{ summary: summaryDto, detail, undo }, ...operations];
  return {
    op_id: opId,
    status,
    summary,
    items: items.map((item) => ({
      seq: item.seq,
      action: item.action,
      status: item.status,
      error_code: item.error_code,
    })),
  };
}

function createEntryOperation(params: {
  readonly target: { readonly root_id: string; readonly rel_path: string };
  readonly kind?: "file" | "folder";
  readonly conflict?: "fail" | "rename" | "replace";
}): OperationResultDto {
  const kind = params.kind ?? "file";
  const relPath = params.target.rel_path;
  const folder = parentOf(relPath);
  const name = chooseDestination(
    folder,
    nameOf(relPath),
    kind === "folder",
    params.conflict ?? "fail",
    [],
  );
  const finalRel = joinRelative(folder, name);
  ensureFolderList(folder);
  if (entryAt(finalRel) !== undefined) {
    removeEntry(finalRel);
  }
  listings[folder] = [
    ...ensureFolderList(folder),
    createEntry(finalRel, kind === "folder" ? "folder" : "file"),
  ];
  if (kind === "folder") {
    listings[finalRel] = [];
  }
  const operationKind: OperationKindDto =
    kind === "folder" ? "create_dir" : "create_file";
  const summary = `${kind === "folder" ? "Create folder" : "Create file"} ${finalRel}`;
  return recordOperation(
    operationKind,
    summary,
    [
      {
        seq: 0,
        action: kind === "folder" ? "mkdir" : "create",
        dst_path: absoluteFor(finalRel),
        status: "done",
      },
    ],
    () => removeQuietly(finalRel),
  );
}

function renameEntryOperation(
  relPath: string,
  newName: string,
): OperationResultDto {
  const entry = entryAt(relPath);
  if (entry === undefined) {
    throw new MockRpcError("NOT_FOUND", "The entry no longer exists");
  }
  const folder = parentOf(relPath);
  if (
    ensureFolderList(folder).some(
      (candidate) =>
        candidate.name.toLowerCase() === newName.toLowerCase() &&
        candidate !== entry,
    )
  ) {
    throw new MockRpcError("ALREADY_EXISTS", "The target already exists");
  }
  const finalRel = joinRelative(folder, newName);
  listings[folder] = ensureFolderList(folder).map((candidate) =>
    candidate === entry
      ? { ...candidate, name: newName, rel_path: finalRel }
      : candidate,
  );
  if (entry.kind === "folder") {
    const prefix = `${relPath.toLowerCase()}\\`;
    for (const key of Object.keys(listings)) {
      if (key.toLowerCase().startsWith(prefix)) {
        const targetKey = finalRel + key.slice(relPath.length);
        listings[targetKey] = (listings[key] ?? []).map((child) => ({
          ...child,
          rel_path: finalRel + child.rel_path.slice(relPath.length),
        }));
        delete listings[key];
      }
    }
    moveUiKeys(relPath, finalRel);
  }
  return recordOperation(
    "rename",
    `Rename ${relPath} to ${newName}`,
    [
      {
        seq: 0,
        action: "rename",
        src_path: absoluteFor(relPath),
        dst_path: absoluteFor(finalRel),
        status: "done",
      },
    ],
    () => {
      const current = entryAt(finalRel);
      if (current === undefined) {
        return;
      }
      const parent = parentOf(finalRel);
      listings[parent] = ensureFolderList(parent).map((candidate) =>
        candidate === current
          ? { ...candidate, name: nameOf(relPath), rel_path: relPath }
          : candidate,
      );
      moveUiKeys(finalRel, relPath);
    },
  );
}

function moveOrCopyOperation(
  params: {
    readonly targets: readonly { readonly rel_path: string }[];
    readonly target_dir: { readonly rel_path: string };
    readonly conflict?: "fail" | "rename" | "replace";
  },
  copying: boolean,
): OperationResultDto {
  const destRel = params.target_dir.rel_path;
  const policy = params.conflict ?? "fail";
  const used: string[] = [];
  const items: OperationItemDetailDto[] = [];
  const undos: (() => void)[] = [];
  for (const [seq, target] of params.targets.entries()) {
    const sourceRel = target.rel_path;
    const source = entryAt(sourceRel);
    if (source === undefined) {
      throw new MockRpcError("NOT_FOUND", "The entry no longer exists");
    }
    const isFolder = source.kind === "folder";
    const finalName = chooseDestination(destRel, source.name, isFolder, policy, used);
    used.push(finalName);
    const finalRel = joinRelative(destRel, finalName);
    ensureFolderList(destRel);
    if (entryAt(finalRel) !== undefined) {
      removeEntry(finalRel);
    }
    if (copying) {
      if (isFolder) {
        copySubtree(sourceRel, finalRel);
      } else {
        listings[destRel] = [
          ...ensureFolderList(destRel),
          {
            ...source,
            name: finalName,
            rel_path: finalRel,
            created_at: Date.now(),
          },
        ];
      }
      undos.push(() => removeQuietly(finalRel));
    } else {
      if (isFolder) {
        moveSubtree(sourceRel, finalRel);
      } else {
        const original = { ...source };
        removeEntry(sourceRel);
        listings[destRel] = [
          ...ensureFolderList(destRel),
          { ...source, name: finalName, rel_path: finalRel },
        ];
        const sourceFolder = parentOf(sourceRel);
        undos.push(() => {
          removeQuietly(finalRel);
          listings[sourceFolder] = [
            ...ensureFolderList(sourceFolder),
            { ...original },
          ];
        });
      }
    }
    items.push({
      seq,
      action: copying ? "copy" : "move",
      src_path: absoluteFor(sourceRel),
      dst_path: absoluteFor(finalRel),
      status: "done",
    });
  }
  const summary = `${copying ? "Copy" : "Move"} ${params.targets.length} ${
    params.targets.length === 1 ? "entry" : "entries"
  } to ${destRel.length === 0 ? "the root" : destRel}`;
  return recordOperation(copying ? "copy" : "move", summary, items, () => {
    for (const undo of undos) {
      undo();
    }
  });
}

function deleteOperation(
  targets: readonly { readonly rel_path: string }[],
): OperationResultDto {
  const items: OperationItemDetailDto[] = targets.map((target, seq) => {
    const entry = entryAt(target.rel_path);
    if (entry === undefined) {
      throw new MockRpcError("NOT_FOUND", "The entry no longer exists");
    }
    return {
      seq,
      action: "recycle",
      src_path: absoluteFor(target.rel_path),
      status: "done",
    };
  });
  for (const target of targets) {
    removeEntry(target.rel_path);
  }
  const summary = `Delete ${targets.length} ${targets.length === 1 ? "entry" : "entries"}`;
  return recordOperation("delete", summary, items, undefined);
}

function undoOperation(opId: string): OperationResultDto {
  const record = operations.find((entry) => entry.summary.op_id === opId);
  if (record === undefined) {
    throw new MockRpcError("NOT_FOUND", "The operation does not exist");
  }
  if (
    record.summary.kind === "delete" ||
    record.detail.items.some((item) => item.action === "recycle")
  ) {
    throw new MockRpcError(
      "UNDO_NOT_POSSIBLE",
      "The operation cannot be undone in its current state",
      { reason: "restore_from_recycle_bin" },
    );
  }
  if (record.summary.status === "undone" || record.summary.undone_by !== null) {
    throw new MockRpcError(
      "UNDO_NOT_POSSIBLE",
      "The operation cannot be undone in its current state",
      { reason: "already_undone" },
    );
  }
  if (record.summary.status !== "succeeded" || record.undo === undefined) {
    throw new MockRpcError(
      "UNDO_NOT_POSSIBLE",
      "The operation cannot be undone in its current state",
      { reason: "changed_since" },
    );
  }
  record.undo();
  const undoId = `op-mock-${nextOperationNumber}`;
  nextOperationNumber += 1;
  const now = Date.now();
  record.summary.status = "undone";
  record.summary.undone_by = undoId;
  record.detail.status = "undone";
  record.detail.undone_by = undoId;
  operations = [
    {
      summary: {
        op_id: undoId,
        kind: "undo",
        status: "succeeded",
        summary: `Undo ${record.summary.summary}`,
        principal: "user:desktop",
        root_id: demoRootId,
        created_at: now,
        started_at: now,
        finished_at: now + 150,
        error_code: null,
        undo_of: record.summary.op_id,
        undone_by: null,
      },
      detail: {
        op_id: undoId,
        kind: "undo",
        status: "succeeded",
        summary: `Undo ${record.summary.summary}`,
        principal: "user:desktop",
        root_id: demoRootId,
        created_at: now,
        started_at: now,
        finished_at: now + 150,
        error_code: null,
        undo_of: record.summary.op_id,
        undone_by: null,
        items: [],
      },
    },
    ...operations,
  ];
  return {
    op_id: undoId,
    status: "succeeded",
    summary: `Undo ${record.summary.summary}`,
    items: [],
  };
}

function historyResult(params: {
  readonly limit?: number | null;
  readonly status?: OperationStatusDto | null;
  readonly principal?: string | null;
}): unknown {
  const limit = Math.min(Math.max(params.limit ?? 200, 1), 1000);
  const entries = [...operations]
    .map((record) => record.summary)
    .filter((entry) => params.status == null || entry.status === params.status)
    .filter((entry) => params.principal == null || entry.principal === params.principal)
    .sort((left, right) => right.created_at - left.created_at);
  return { operations: entries.slice(0, limit), next_cursor: null };
}

// ---- Agent profiles, grants and approvals (S6-07) ---------------------------------------

const grantablePermissions: readonly PermissionDto[] = [
  "filesystem.read",
  "filesystem.search",
  "filesystem.create",
  "filesystem.modify",
  "filesystem.move",
];

function approvalKind(approval: ApprovalDto): OperationKindDto {
  const actions = approval.preview.paths.map((entry) => entry.action);
  if (actions.includes("write")) {
    return "edit";
  }
  if (actions.includes("move")) {
    return "move";
  }
  if (actions.includes("copy")) {
    return "copy";
  }
  if (actions.includes("rename")) {
    return "rename";
  }
  if (actions.includes("mkdir")) {
    return "create_dir";
  }
  return "create_file";
}

function approvalSummary(approval: ApprovalDto): string {
  const name = approval.requested_by.replace(/^agent:/, "");
  const paths = approval.preview.paths;
  const first = paths[0];
  const fileName = (path: string | undefined | null): string =>
    path === undefined || path === null ? "" : path.split(/[\\/]/).pop() ?? path;
  if (approvalKind(approval) === "edit" && first !== undefined) {
    return `Edit ${fileName(first.path)}`;
  }
  return `Apply ${name}'s change to ${paths.length} ${paths.length === 1 ? "file" : "files"}`;
}

function recordApprovalOperation(approval: ApprovalDto): OperationResultDto {
  const now = Date.now();
  const kind = approvalKind(approval);
  const summary = approvalSummary(approval);
  const items: OperationItemDetailDto[] = approval.preview.paths.map((entry, seq) => ({
    seq,
    action: entry.action,
    status: "done",
    src_path: entry.source_path ?? null,
    dst_path: entry.path,
    error_code: null,
  }));
  const operationSummary: OperationSummaryDto = {
    op_id: approval.op_id,
    kind,
    status: "succeeded",
    summary,
    principal: approval.requested_by,
    root_id: demoRootId,
    created_at: now,
    started_at: now,
    finished_at: now + 250,
    error_code: null,
    undo_of: null,
    undone_by: null,
  };
  operations = [
    {
      summary: operationSummary,
      detail: { ...operationSummary, items },
      undo: () => {},
    },
    ...operations.filter((entry) => entry.summary.op_id !== approval.op_id),
  ];
  return {
    op_id: approval.op_id,
    status: "succeeded",
    summary,
    items: items.map((item) => ({
      seq: item.seq,
      action: item.action,
      status: item.status,
      error_code: item.error_code,
    })),
  };
}

function grantsForRoot(profileId: string, rootId: string): GrantDto[] {
  return grants
    .filter((grant) => grant.profile_id === profileId && grant.root_id === rootId)
    .sort((left, right) => left.permission.localeCompare(right.permission));
}

// ---- AI providers, context preview and chat (S7-04) ---------------------------------------

const initialAiProviders: AiProviderDto[] = [
  {
    provider_id: "llama-local",
    kind: "openai_compatible",
    display_name: "Llama 3.1 8B",
    base_url: "http://127.0.0.1:11434/v1",
    default_model: "llama3.1:8b",
    locality: "local",
    effective_locality: "local",
    allow_file_content: true,
    enabled: true,
    has_secret: false,
    created_at: 1796544000000,
    updated_at: 1796544000000,
  },
  {
    provider_id: "anthropic-cloud",
    kind: "openai_compatible",
    display_name: "Anthropic Claude",
    base_url: "https://api.anthropic.example/v1",
    default_model: "claude-sonnet",
    locality: "cloud",
    effective_locality: "cloud",
    allow_file_content: true,
    enabled: true,
    has_secret: true,
    created_at: 1796544000000,
    updated_at: 1796544000000,
  },
];

let aiProviders: AiProviderDto[] = initialAiProviders.map((provider) => ({
  ...provider,
}));

let aiContextCounter = 0;
const aiContexts = new Map<
  string,
  { readonly providerId: string; readonly roots: readonly string[] }
>();

interface PendingChat {
  readonly timers: Array<ReturnType<typeof setTimeout>>;
  cancelled: boolean;
}

const pendingChats = new Map<string, PendingChat>();

function isLoopbackUrl(rawUrl: string): boolean {
  try {
    const url = new URL(rawUrl.trim());
    if (url.protocol !== "http:" && url.protocol !== "https:") {
      return false;
    }
    const host = url.hostname.toLowerCase();
    return host === "localhost" || host === "127.0.0.1" || host === "[::1]" || host === "::1";
  } catch {
    return false;
  }
}

function effectiveLocality(provider: {
  readonly locality: "local" | "cloud";
  readonly base_url: string;
}): "local" | "cloud" {
  return provider.locality === "local" && isLoopbackUrl(provider.base_url)
    ? "local"
    : "cloud";
}

function emitMockEvent(event: Event): void {
  for (const listener of eventListeners) {
    listener(event);
  }
}

const binaryExtensions = new Set([
  "docx",
  "doc",
  "pdf",
  "xlsx",
  "xls",
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "bmp",
  "ico",
  "zip",
  "rar",
  "7z",
  "exe",
  "dll",
  "ai",
]);

function fakeHash(value: string): string {
  let hash = 2166136261;
  for (let index = 0; index < value.length; index += 1) {
    hash ^= value.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return `blake3:mock-${(hash >>> 0).toString(16).padStart(8, "0")}`;
}

function prepareMockContext(
  providerId: string,
  fileRefs: readonly AiContextFileRef[],
): AiPrepareContextResult {
  const provider = aiProviders.find((entry) => entry.provider_id === providerId);
  if (provider === undefined) {
    throw new MockRpcError("NOT_FOUND", "The AI provider does not exist");
  }
  if (fileRefs.length > 50) {
    throw new MockRpcError("INVALID_ARGUMENT", "At most 50 files can be added to a context");
  }
  const files: AiContextFileDto[] = [];
  const skipped: AiSkippedFileDto[] = [];
  const involvedRoots = new Set<string>();
  let totalBytes = 0;
  for (const ref of fileRefs) {
    const entry = findEntry(ref.path);
    if (entry === undefined || entry.kind === "folder") {
      throw new MockRpcError("NOT_FOUND", "The requested file does not exist");
    }
    const name = fileNameOf(ref.path).toLowerCase();
    const extension = extensionOf(name);
    if (name.startsWith(".env") || name.includes("secret") || name.includes("password")) {
      skipped.push({ root_id: ref.root_id, path: ref.path, reason: "SENSITIVE_FILE" });
      continue;
    }
    if (binaryExtensions.has(extension)) {
      skipped.push({ root_id: ref.root_id, path: ref.path, reason: "BINARY_CONTENT" });
      continue;
    }
    const bytes = entry.size ?? contentFor(ref.path)?.length ?? 0;
    files.push({
      root_id: ref.root_id,
      path: ref.path,
      bytes,
      hash: fakeHash(`${ref.root_id}|${ref.path}|${bytes}`),
    });
    involvedRoots.add(ref.root_id);
    totalBytes += bytes;
  }
  const locality = effectiveLocality(provider);
  const missing: AiMissingKey[] = [];
  if (!provider.allow_file_content) {
    missing.push("provider_allow_file_content");
  }
  if (locality === "cloud" && files.length > 0) {
    const allRootsAllowed = [...involvedRoots].every(
      (rootId) => roots.find((root) => root.root_id === rootId)?.ai_cloud_allowed === true,
    );
    if (!allRootsAllowed) {
      missing.push("root_ai_cloud_allowed");
    }
    missing.push("user_confirmation");
  }
  const contextId = `ctx-mock-${++aiContextCounter}`;
  aiContexts.set(contextId, {
    providerId: provider.provider_id,
    roots: [...involvedRoots],
  });
  return {
    context_id: contextId,
    provider: { ...provider, effective_locality: locality },
    effective_locality: locality,
    files,
    skipped,
    total_bytes: totalBytes,
    leaves_device: locality === "cloud" && files.length > 0,
    missing_keys: missing,
  };
}

function fileNameOf(relPath: string): string {
  const parts = relPath.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? relPath;
}

function startMockChat(params: {
  readonly request_id: string;
  readonly context_id?: string | null;
  readonly confirmed?: boolean;
}): Record<string, unknown> {
  if (pendingChats.size > 0) {
    throw new MockRpcError("CONFLICT", "A chat request is already running", {
      reason: "chat_in_progress",
    });
  }
  if (params.context_id !== undefined && params.context_id !== null) {
    const context = aiContexts.get(params.context_id);
    if (context === undefined) {
      throw new MockRpcError("NOT_FOUND", "The AI context expired or was already used");
    }
    const provider = aiProviders.find(
      (entry) => entry.provider_id === context.providerId,
    );
    if (provider === undefined) {
      throw new MockRpcError("NOT_FOUND", "The AI provider does not exist");
    }
    const locality = effectiveLocality(provider);
    const missing: AiMissingKey[] = [];
    if (!provider.allow_file_content) {
      missing.push("provider_allow_file_content");
    }
    if (locality === "cloud") {
      const allRootsAllowed = context.roots.every(
        (rootId) => roots.find((root) => root.root_id === rootId)?.ai_cloud_allowed === true,
      );
      if (!allRootsAllowed) {
        missing.push("root_ai_cloud_allowed");
      }
      if (params.confirmed !== true) {
        missing.push("user_confirmation");
      }
    }
    if (missing.length > 0) {
      throw new MockRpcError(
        "CLOUD_TRANSFER_DENIED",
        "The cloud transfer is missing a required key",
        { missing_keys: missing },
      );
    }
    aiContexts.delete(params.context_id);
  }
  const chunks = [
    "Three substantive changes in v4:\n\n",
    "• The wordmark clear-space rule now follows cap height instead of a fixed 12 mm.\n",
    "• Two secondary colours, Tide and Sand, replace Slate.\n",
    "• Photography adds a “no filters” rule for coastal imagery, matching Campaign Brief Q1.\n\n",
    "Open questions: does Sand hold enough contrast on uncoated print stock, and should the old Slate assets in Print be archived?",
  ];
  const pending: PendingChat = { timers: [], cancelled: false };
  pendingChats.set(params.request_id, pending);
  let delay = 30;
  chunks.forEach((delta, index) => {
    const timer = setTimeout(() => {
      if (pending.cancelled) {
        return;
      }
      emitMockEvent({ event: "ai.chunk", request_id: params.request_id, delta });
      if (index === chunks.length - 1) {
        emitMockEvent({ event: "ai.done", request_id: params.request_id });
        pendingChats.delete(params.request_id);
      }
    }, delay);
    pending.timers.push(timer);
    delay += 60;
  });
  return { request_id: params.request_id };
}

function mockDecideApproval(params: {
  readonly approval_id: string;
  readonly decision: "approve" | "reject";
  readonly note?: string | null;
}): { readonly approval: ApprovalDto; readonly operation: OperationResultDto } {
  const approval = approvals.find((entry) => entry.approval_id === params.approval_id);
  if (approval === undefined) {
    throw new MockRpcError("NOT_FOUND", "The approval does not exist");
  }
  if (approval.status !== "pending") {
    throw new MockRpcError("CONFLICT", "The approval was already decided", {
      reason: "already_decided",
    });
  }
  const now = Date.now();
  const status = params.decision === "approve" ? "approved" : "rejected";
  const decided: ApprovalDto & { fixtureOpId: string } = {
    ...approval,
    status,
    decided_by: "user:desktop",
    decided_at: now,
  };
  approvals = approvals.filter((entry) => entry.approval_id !== approval.approval_id);
  const operation =
    params.decision === "approve"
      ? recordApprovalOperation(decided)
      : {
          op_id: decided.op_id,
          status: "rejected" as const,
          summary: approvalSummary(decided),
          items: [],
        };
  const { fixtureOpId: _fixtureOpId, ...dto } = decided;
  void _fixtureOpId;
  return { approval: dto, operation };
}

/**
 * Answers one JSON-RPC envelope from the fixtures.
 *
 * Methods without a fixture produce a JSON-RPC error so a forgotten fixture fails the test instead
 * of silently rendering an empty UI.
 */
export function mockNexusCall(envelope: RpcRequest): Promise<unknown> {
  const fixed = fixtures[envelope.method];
  if (fixed !== undefined) {
    return Promise.resolve(result(envelope.id, fixed));
  }

  switch (envelope.method) {
    case "roots.list":
      return Promise.resolve(result(envelope.id, { roots }));
    case "roots.add": {
      const root = addRoot(envelope.params.path, envelope.params.display_name);
      roots = [...roots, root];
      return Promise.resolve(result(envelope.id, root));
    }
    case "roots.remove": {
      const removed = envelope.params.root_id;
      if (!roots.some((entry) => entry.root_id === removed)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The storage root does not exist"),
          ),
        );
      }
      roots = roots.filter((entry) => entry.root_id !== removed);
      return Promise.resolve(result(envelope.id, { root_id: removed }));
    }
    case "volumes.list":
      return Promise.resolve(
        result(envelope.id, {
          volumes: ["C", "E"].map((letter) => ({
            volume_id: `volume-${letter}`,
            label: letter === "C" ? "Windows" : "Backup",
            fs_type: "NTFS",
            mount_points: [`${letter}:\\`],
            is_removable: letter === "E",
            total_bytes: 512110190592,
            free_bytes: 107374182400,
          })),
        }),
      );
    case "roots.create_managed": {
      const root = createManagedRoot();
      roots = [...roots, root];
      return Promise.resolve(result(envelope.id, root));
    }
    case "roots.update": {
      const root = roots.find(
        (entry) => entry.root_id === envelope.params.root_id,
      );
      if (root === undefined) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The storage root does not exist"),
          ),
        );
      }
      const updated: RootDto = {
        ...root,
        display_name: envelope.params.display_name ?? root.display_name,
        ai_cloud_allowed:
          envelope.params.ai_cloud_allowed === undefined ||
          envelope.params.ai_cloud_allowed === null
            ? root.ai_cloud_allowed
            : envelope.params.ai_cloud_allowed,
      };
      roots = roots.map((entry) =>
        entry.root_id === updated.root_id ? updated : entry,
      );
      return Promise.resolve(result(envelope.id, updated));
    }
    case "files.list":
      return Promise.resolve(
        result(
          envelope.id,
          listFolder(
            envelope.params.rel_path ?? "",
            envelope.params.filter,
            envelope.params.limit,
            envelope.params.cursor,
          ),
        ),
      );
    case "files.read": {
      const target = envelope.params.target;
      if ("rel_path" in target) {
        const read = readFile(
          target.rel_path,
          envelope.params.offset ?? 0,
          envelope.params.max_bytes ?? 1024 * 1024,
          envelope.params.encoding,
        );
        if (read !== null) {
          return Promise.resolve(result(envelope.id, read));
        }
      }
      return Promise.resolve(error(envelope.id, "The fixture has no content for this target."));
    }
    case "search.files":
      return Promise.resolve(result(envelope.id, searchResult("name", envelope.params)));
    case "search.content":
      return Promise.resolve(result(envelope.id, searchResult("content", envelope.params)));
    case "files.get_metadata": {
      const target = envelope.params.target;
      if ("root_id" in target) {
        const metadata = getMetadata(target.root_id, target.rel_path);
        if (metadata !== null) {
          return Promise.resolve(result(envelope.id, metadata));
        }
        return Promise.resolve(error(envelope.id, "The fixture has no such entry."));
      }
      if ("path" in target) {
        const lower = target.path.toLowerCase();
        const root = roots.find(
          (entry) =>
            lower === entry.path.toLowerCase() ||
            lower.startsWith(`${entry.path.toLowerCase()}\\`),
        );
        if (root !== undefined) {
          const relPath = target.path.slice(root.path.length).replace(/^[\\/]+/, "");
          const metadata = getMetadata(root.root_id, relPath);
          if (metadata !== null) {
            return Promise.resolve(result(envelope.id, metadata));
          }
        }
        return Promise.resolve(error(envelope.id, "The fixture has no such entry."));
      }
      return Promise.resolve(error(envelope.id, "The fixture only knows root-relative targets."));
    }
    case "files.open_external":
      return Promise.resolve(result(envelope.id, {}));
    case "files.create": {
      try {
        return Promise.resolve(result(envelope.id, createEntryOperation(envelope.params as never)));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "files.rename": {
      try {
        const relPath = targetRelPath(envelope.params.target);
        if (relPath === null) {
          throw new MockRpcError(
            "INVALID_ARGUMENT",
            "The fixture only renames root-relative targets",
          );
        }
        return Promise.resolve(
          result(envelope.id, renameEntryOperation(relPath, envelope.params.new_name)),
        );
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "files.move": {
      try {
        return Promise.resolve(
          result(envelope.id, moveOrCopyOperation(envelope.params as never, false)),
        );
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "files.copy": {
      try {
        return Promise.resolve(
          result(envelope.id, moveOrCopyOperation(envelope.params as never, true)),
        );
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "files.delete": {
      try {
        return Promise.resolve(
          result(envelope.id, deleteOperation(envelope.params.targets as never)),
        );
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "ops.history":
      return Promise.resolve(result(envelope.id, historyResult(envelope.params)));
    case "ops.get": {
      const record = operations.find(
        (entry) => entry.summary.op_id === envelope.params.op_id,
      );
      if (record === undefined) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The operation does not exist"),
          ),
        );
      }
      return Promise.resolve(result(envelope.id, { operation: record.detail }));
    }
    case "ops.undo": {
      try {
        return Promise.resolve(result(envelope.id, undoOperation(envelope.params.op_id)));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "projects.list":
      return Promise.resolve(result(envelope.id, { projects }));
    case "projects.create": {
      const name = envelope.params.name.trim();
      if (name.length === 0 || name.length > 60) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "A project name has 1 to 60 characters"),
          ),
        );
      }
      const exists = projects.some(
        (entry) => entry.name.toLowerCase() === name.toLowerCase(),
      );
      if (exists) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "A project with this name exists", {
              reason: "duplicate_name",
            }),
          ),
        );
      }
      const project: ProjectDto = {
        project_id: `project-${nextProjectNumber}`,
        name,
        description: envelope.params.description ?? null,
        ai_context: envelope.params.ai_context ?? null,
        primary_root_id: envelope.params.primary_root_id ?? null,
        created_at: Date.now(),
        updated_at: Date.now(),
        files: [],
      };
      nextProjectNumber += 1;
      projects = [...projects, project];
      return Promise.resolve(result(envelope.id, { project }));
    }
    case "projects.update": {
      try {
        const project = findProject(envelope.params.project_id);
        const name = envelope.params.name?.trim();
        if (name !== undefined && (name.length === 0 || name.length > 60)) {
          throw new MockRpcError("INVALID_ARGUMENT", "A project name has 1 to 60 characters");
        }
        if (
          name !== undefined &&
          projects.some(
            (entry) =>
              entry.project_id !== project.project_id &&
              entry.name.toLowerCase() === name.toLowerCase(),
          )
        ) {
          throw new MockRpcError("INVALID_ARGUMENT", "A project with this name exists", {
            reason: "duplicate_name",
          });
        }
        const description = envelope.params.description;
        const aiContext = envelope.params.ai_context;
        const changed: ProjectDto = {
          ...project,
          name: name ?? project.name,
          description:
            description === undefined || description === null
              ? project.description
              : description.trim() === ""
                ? null
                : description,
          ai_context:
            aiContext === undefined || aiContext === null
              ? project.ai_context
              : aiContext.trim() === ""
                ? null
                : aiContext,
          updated_at: Date.now(),
        };
        projects = projects.map((entry) =>
          entry.project_id === changed.project_id ? changed : entry,
        );
        return Promise.resolve(result(envelope.id, { project: changed }));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "projects.add_files": {
      try {
        const project = findProject(envelope.params.project_id);
        const targets = envelope.params.targets as readonly MockTarget[];
        if (targets.length === 0) {
          throw new MockRpcError("INVALID_ARGUMENT", "At least one file is required");
        }
        if (targets.length > 1000) {
          throw new MockRpcError(
            "TOO_LARGE",
            "At most 1000 files can be added or removed at once",
          );
        }
        let files = [...project.files];
        let added = 0;
        for (const target of targets) {
          const file = projectFile(target, envelope.params.role ?? "member");
          const index = files.findIndex((entry) => entry.rel_path === file.rel_path);
          if (index < 0) {
            files = [...files, file];
          } else {
            files = files.map((entry, position) =>
              position === index ? { ...entry, role: file.role } : entry,
            );
          }
          added += 1;
        }
        const changed: ProjectDto = { ...project, files, updated_at: Date.now() };
        projects = projects.map((entry) =>
          entry.project_id === changed.project_id ? changed : entry,
        );
        return Promise.resolve(result(envelope.id, { project: changed, added }));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "projects.remove_files": {
      try {
        const project = findProject(envelope.params.project_id);
        const targets = envelope.params.targets as readonly MockTarget[];
        const relPaths = new Set(
          targets
            .map(targetRelPath)
            .filter((value): value is string => value !== null),
        );
        const files = project.files.filter((entry) => !relPaths.has(entry.rel_path));
        const removed = project.files.length - files.length;
        const changed: ProjectDto = { ...project, files, updated_at: Date.now() };
        projects = projects.map((entry) =>
          entry.project_id === changed.project_id ? changed : entry,
        );
        return Promise.resolve(result(envelope.id, { project: changed, removed }));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "settings.get": {
      const keys =
        envelope.params.keys ??
        ["index.content.enabled", "index.content.max_bytes", "user.display_name"];
      return Promise.resolve(
        result(envelope.id, {
          settings: keys.map((key) => ({
            key,
            value:
              key === "user.display_name"
                ? displayName
                : key === "index.content.enabled"
                  ? true
                  : 2 * 1024 * 1024,
          })),
        }),
      );
    }
    case "settings.set": {
      const value = envelope.params.value;
      if (envelope.params.key === "user.display_name") {
        if (
          typeof value !== "string" ||
          value.trim().length > 40 ||
          [...value].some((character) => character.charCodeAt(0) < 32)
        ) {
          return Promise.resolve(
            error(envelope.id, "The value does not fit the setting user.display_name"),
          );
        }
        displayName = value.trim();
      }
      return Promise.resolve(
        result(envelope.id, {
          setting: {
            key: envelope.params.key,
            value:
              envelope.params.key === "user.display_name" ? displayName : value,
          },
        }),
      );
    }
    case "tags.list":
      return Promise.resolve(result(envelope.id, { tags }));    case "tags.create": {
      const name = envelope.params.name.trim();
      if (name.length === 0 || tags.some((tag) => tag.name.toLowerCase() === name.toLowerCase())) {
        return Promise.resolve(error(envelope.id, "The tag name is empty or already in use."));
      }
      if (!validTagColor(envelope.params.color)) {
        return Promise.resolve(error(envelope.id, "The tag colour is invalid."));
      }
      const tag: TagDto = {
        tag_id: `tag-created-${nextTagNumber}`,
        name,
        color: envelope.params.color ?? null,
      };
      nextTagNumber += 1;
      tags = [...tags, tag];
      return Promise.resolve(result(envelope.id, { tag }));
    }
    case "tags.update": {
      const tag = tags.find((entry) => entry.tag_id === envelope.params.tag_id);
      if (tag === undefined) {
        return Promise.resolve(error(envelope.id, "The fixture has no such tag."));
      }
      const name = envelope.params.name?.trim() ?? tag.name;
      if (
        name.length === 0 ||
        tags.some(
          (entry) => entry.tag_id !== tag.tag_id && entry.name.toLowerCase() === name.toLowerCase(),
        )
      ) {
        return Promise.resolve(error(envelope.id, "The tag name is empty or already in use."));
      }
      if (!validTagColor(envelope.params.color)) {
        return Promise.resolve(error(envelope.id, "The tag colour is invalid."));
      }
      const color =
        envelope.params.color === ""
          ? null
          : envelope.params.color === undefined || envelope.params.color === null
            ? tag.color ?? null
            : envelope.params.color;
      const updated: TagDto = { ...tag, name, color };
      tags = tags.map((entry) => (entry.tag_id === tag.tag_id ? updated : entry));
      return Promise.resolve(result(envelope.id, { tag: updated }));
    }
    case "tags.delete": {
      const exists = tags.some((tag) => tag.tag_id === envelope.params.tag_id);
      if (!exists) {
        return Promise.resolve(error(envelope.id, "The fixture has no such tag."));
      }
      tags = tags.filter((tag) => tag.tag_id !== envelope.params.tag_id);
      for (const [relPath, ids] of tagAssignments) {
        tagAssignments.set(
          relPath,
          ids.filter((id) => id !== envelope.params.tag_id),
        );
      }
      return Promise.resolve(result(envelope.id, { tag_id: envelope.params.tag_id }));
    }
    case "tags.assign": {
      if (!tags.some((tag) => tag.tag_id === envelope.params.tag_id)) {
        return Promise.resolve(error(envelope.id, "The fixture has no such tag."));
      }
      return Promise.resolve(
        result(envelope.id, {
          tag_id: envelope.params.tag_id,
          assigned: changeTags(envelope.params.tag_id, envelope.params.targets, true),
        }),
      );
    }
    case "tags.unassign": {
      if (!tags.some((tag) => tag.tag_id === envelope.params.tag_id)) {
        return Promise.resolve(error(envelope.id, "The fixture has no such tag."));
      }
      return Promise.resolve(
        result(envelope.id, {
          tag_id: envelope.params.tag_id,
          removed: changeTags(envelope.params.tag_id, envelope.params.targets, false),
        }),
      );
    }
    case "ui.appearance.set": {
      const relPath = targetRelPath(envelope.params.target);
      if (relPath === null || findEntry(relPath) === undefined) {
        return Promise.resolve(error(envelope.id, "The fixture has no such entry."));
      }
      if (envelope.params.color === "grey") {
        folderColors.delete(relPath);
      } else {
        folderColors.set(relPath, envelope.params.color);
      }
      return Promise.resolve(result(envelope.id, { color: envelope.params.color }));
    }
    case "ui.pins.list":
      return Promise.resolve(result(envelope.id, { pins }));
    case "ui.pins.add": {
      const pin = targetPin(envelope.params.target, envelope.params.placement ?? "both");
      if (pin === null) {
        return Promise.resolve(error(envelope.id, "The fixture has no such entry."));
      }
      pins = [...pins.filter((entry) => entry.rel_path !== pin.rel_path), pin];
      return Promise.resolve(result(envelope.id, { pin }));
    }
    case "ui.pins.remove": {
      const relPath = targetRelPath(envelope.params.target);
      const before = pins.length;
      pins = pins.filter((entry) => entry.rel_path !== relPath);
      return Promise.resolve(result(envelope.id, { removed: pins.length !== before }));
    }
    case "ui.pins.reorder":
      return Promise.resolve(result(envelope.id, { pins }));
    case "ui.recent.list": {
      const limit = Math.min(Math.max(envelope.params.limit ?? 20, 1), 200);
      const entries = [...recent]
        .sort((a, b) => b.opened_at - a.opened_at)
        .slice(0, limit);
      return Promise.resolve(result(envelope.id, { entries }));
    }
    case "ui.recent.touch": {
      const openedAt = touchRecentEntry(envelope.params.target);
      if (openedAt === null) {
        return Promise.resolve(error(envelope.id, "The fixture has no such entry."));
      }
      return Promise.resolve(result(envelope.id, { opened_at: openedAt }));
    }
    case "profiles.list":
      return Promise.resolve(
        result(envelope.id, { profiles: [...profiles] } satisfies ProfilesListResult),
      );
    case "profiles.create": {
      const profileId = envelope.params.profile_id;
      const displayName = envelope.params.display_name.trim();
      if (!/^[a-z0-9-]{2,40}$/.test(profileId)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError(
              "INVALID_ARGUMENT",
              "The profile identifier must be a slug of 2 to 40 characters [a-z0-9-]",
              { reason: "invalid_profile_id" },
            ),
          ),
        );
      }
      if (displayName.length === 0 || displayName.length > 100) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "The display name has 1 to 100 characters", {
              reason: "invalid_display_name",
            }),
          ),
        );
      }
      if (profiles.some((profile) => profile.profile_id === profileId)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "A profile with this identifier exists", {
              reason: "duplicate_profile",
            }),
          ),
        );
      }
      const now = Date.now();
      const profile: AgentProfileDto = {
        profile_id: profileId,
        display_name: displayName,
        enabled: envelope.params.enabled ?? true,
        rate_limit_per_min: envelope.params.rate_limit_per_min ?? 120,
        max_read_bytes: envelope.params.max_read_bytes ?? 1048576,
        created_at: now,
        updated_at: now,
      };
      profiles = [...profiles, profile];
      return Promise.resolve(result(envelope.id, { profile }));
    }
    case "profiles.update": {
      const existing = profiles.find(
        (profile) => profile.profile_id === envelope.params.profile_id,
      );
      if (existing === undefined) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The agent profile does not exist", {
              reason: "unknown_profile",
            }),
          ),
        );
      }
      const updated: AgentProfileDto = {
        ...existing,
        display_name: envelope.params.display_name?.trim() ?? existing.display_name,
        enabled: envelope.params.enabled ?? existing.enabled,
        rate_limit_per_min:
          envelope.params.rate_limit_per_min ?? existing.rate_limit_per_min,
        max_read_bytes: envelope.params.max_read_bytes ?? existing.max_read_bytes,
        updated_at: Date.now(),
      };
      profiles = profiles.map((profile) =>
        profile.profile_id === updated.profile_id ? updated : profile,
      );
      return Promise.resolve(result(envelope.id, { profile: updated }));
    }
    case "profiles.delete": {
      const exists = profiles.some(
        (profile) => profile.profile_id === envelope.params.profile_id,
      );
      if (!exists) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The agent profile does not exist", {
              reason: "unknown_profile",
            }),
          ),
        );
      }
      profiles = profiles.filter(
        (profile) => profile.profile_id !== envelope.params.profile_id,
      );
      grants = grants.filter(
        (grant) => grant.profile_id !== envelope.params.profile_id,
      );
      approvals = approvals.filter(
        (approval) =>
          approval.requested_by !== `agent:${envelope.params.profile_id}`,
      );
      return Promise.resolve(
        result(envelope.id, { profile_id: envelope.params.profile_id }),
      );
    }
    case "grants.list": {
      const filter = envelope.params.profile_id;
      const list = grants.filter(
        (grant) => filter === undefined || filter === null || grant.profile_id === filter,
      );
      return Promise.resolve(result(envelope.id, { grants: list }));
    }
    case "grants.set": {
      const { profile_id: profileId, root_id: rootId } = envelope.params;
      if (envelope.params.permission === "filesystem.delete") {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError(
              "INVALID_ARGUMENT",
              "The permission filesystem.delete cannot be granted to an agent",
              { reason: "delete_not_grantable" },
            ),
          ),
        );
      }
      if (!profiles.some((profile) => profile.profile_id === profileId)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The agent profile does not exist", {
              reason: "unknown_profile",
            }),
          ),
        );
      }
      if (!roots.some((root) => root.root_id === rootId)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The storage root does not exist"),
          ),
        );
      }
      const setMode = (permission: PermissionDto, mode: GrantModeDto | null): void => {
        const rest = grants.filter(
          (grant) =>
            !(
              grant.profile_id === profileId &&
              grant.root_id === rootId &&
              grant.permission === permission
            ),
        );
        grants = mode === null ? rest : [...rest, { profile_id: profileId, root_id: rootId, permission, mode }];
      };
      if (envelope.params.assign_root === true) {
        for (const permission of grantablePermissions) {
          const mode: GrantModeDto =
            permission === "filesystem.read" || permission === "filesystem.search"
              ? "allow"
              : "approval_required";
          setMode(permission, mode);
        }
      } else if (envelope.params.permission !== undefined && envelope.params.permission !== null) {
        setMode(envelope.params.permission, envelope.params.mode ?? null);
      } else {
        return Promise.resolve(error(envelope.id, "Either assign_root or a permission is required."));
      }
      return Promise.resolve(
        result(envelope.id, { grants: grantsForRoot(profileId, rootId) }),
      );
    }
    case "approvals.list":
      return Promise.resolve(
        result(envelope.id, {
          approvals: approvals.map(({ fixtureOpId: _fixtureOpId, ...approval }) => {
            void _fixtureOpId;
            return approval;
          }),
        }),
      );
    case "approvals.decide": {
      try {
        const decided = mockDecideApproval(envelope.params);
        for (const listener of eventListeners) {
          listener({
            event: "approval.decided",
            approval_id: decided.approval.approval_id,
            op_id: decided.approval.op_id,
            status: decided.approval.status === "approved" ? "approved" : "rejected",
            decided_by: "user:desktop",
          });
        }
        return Promise.resolve(result(envelope.id, decided));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "audit.list": {
      const limit = envelope.params.limit ?? 200;
      if (!Number.isInteger(limit) || limit < 1 || limit > 1000) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "The limit must be between 1 and 1000"),
          ),
        );
      }
      const cursor = envelope.params.cursor;
      const before = cursor === undefined || cursor === null ? null : Number(cursor);
      if (cursor !== undefined && cursor !== null && !Number.isFinite(before)) {
        return Promise.resolve(
          mockErrorEnvelope(envelope.id, new MockRpcError("INVALID_ARGUMENT", "The cursor is invalid")),
        );
      }
      const filtered = auditEvents
        .filter(
          (event) =>
            (envelope.params.principal === undefined ||
              envelope.params.principal === null ||
              event.principal === envelope.params.principal) &&
            (envelope.params.event_type === undefined ||
              envelope.params.event_type === null ||
              event.event_type === envelope.params.event_type) &&
            (envelope.params.created_after === undefined ||
              envelope.params.created_after === null ||
              event.ts >= envelope.params.created_after) &&
            (envelope.params.created_before === undefined ||
              envelope.params.created_before === null ||
              event.ts <= envelope.params.created_before) &&
            (before === null || event.event_id < before),
        )
        .sort((left, right) => right.event_id - left.event_id);
      const page = filtered.slice(0, limit);
      const nextCursor =
        filtered.length > limit && page.length > 0
          ? String(page[page.length - 1]!.event_id)
          : null;
      return Promise.resolve(result(envelope.id, { events: page, next_cursor: nextCursor }));
    }
    case "audit.export": {
      const filtered = auditEvents.filter(
        (event) =>
          (envelope.params.principal === undefined ||
            envelope.params.principal === null ||
            event.principal === envelope.params.principal) &&
          (envelope.params.event_type === undefined ||
            envelope.params.event_type === null ||
            event.event_type === envelope.params.event_type) &&
          (envelope.params.created_after === undefined ||
            envelope.params.created_after === null ||
            event.ts >= envelope.params.created_after) &&
          (envelope.params.created_before === undefined ||
            envelope.params.created_before === null ||
            event.ts <= envelope.params.created_before),
      );
      return Promise.resolve(
        result(envelope.id, {
          directory: envelope.params.target_dir,
          file_name: "nexus-audit.jsonl",
          event_count: filtered.length,
          written: envelope.params.dry_run !== true,
        }),
      );
    }
    case "diagnostics.report": {
      const files = [
        "nexus-report/report.json",
        "nexus-report/settings.json",
        "nexus-report/logs/nexusd.log.2026-12-21",
      ];
      return Promise.resolve(
        result(envelope.id, {
          directory: envelope.params.target_dir,
          folder_name: "nexus-report",
          files,
          version: "0.1.0",
          windows_build: "10.0.22631",
          written: envelope.params.dry_run !== true,
        }),
      );
    }
    case "ai.providers.list":
      return Promise.resolve(
        result(envelope.id, { providers: aiProviders.map((provider) => ({ ...provider })) }),
      );
    case "ai.providers.add": {
      const providerId = envelope.params.provider_id;
      if (!/^[a-z0-9-]{2,40}$/.test(providerId)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "The provider identifier must be a slug"),
          ),
        );
      }
      if (aiProviders.some((provider) => provider.provider_id === providerId)) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "A provider with this identifier exists"),
          ),
        );
      }
      const baseUrl = envelope.params.base_url.trim();
      if (
        !baseUrl.startsWith("https://") &&
        !(
          baseUrl.startsWith("http://") &&
          isLoopbackUrl(baseUrl)
        )
      ) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "The base URL must be https or a loopback URL"),
          ),
        );
      }
      const now = Date.now();
      const provider: AiProviderDto = {
        provider_id: providerId,
        kind: "openai_compatible",
        display_name: envelope.params.display_name.trim(),
        base_url: baseUrl,
        default_model: envelope.params.default_model.trim(),
        locality: envelope.params.locality,
        effective_locality: effectiveLocality({
          locality: envelope.params.locality,
          base_url: baseUrl,
        }),
        allow_file_content: envelope.params.allow_file_content ?? false,
        enabled: envelope.params.enabled ?? true,
        has_secret: false,
        created_at: now,
        updated_at: now,
      };
      aiProviders = [...aiProviders, provider];
      return Promise.resolve(result(envelope.id, { provider: { ...provider } }));
    }
    case "ai.providers.update": {
      const existing = aiProviders.find(
        (provider) => provider.provider_id === envelope.params.provider_id,
      );
      if (existing === undefined) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The AI provider does not exist"),
          ),
        );
      }
      const baseUrl = envelope.params.base_url ?? existing.base_url;
      const locality = envelope.params.locality ?? existing.locality;
      const updated: AiProviderDto = {
        ...existing,
        display_name: envelope.params.display_name ?? existing.display_name,
        base_url: baseUrl,
        default_model: envelope.params.default_model ?? existing.default_model,
        locality,
        effective_locality: effectiveLocality({ locality, base_url: baseUrl }),
        allow_file_content:
          envelope.params.allow_file_content ?? existing.allow_file_content,
        enabled: envelope.params.enabled ?? existing.enabled,
        updated_at: Date.now(),
      };
      aiProviders = aiProviders.map((provider) =>
        provider.provider_id === updated.provider_id ? updated : provider,
      );
      return Promise.resolve(result(envelope.id, { provider: { ...updated } }));
    }
    case "ai.providers.remove": {
      const exists = aiProviders.some(
        (provider) => provider.provider_id === envelope.params.provider_id,
      );
      if (!exists) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The AI provider does not exist"),
          ),
        );
      }
      aiProviders = aiProviders.filter(
        (provider) => provider.provider_id !== envelope.params.provider_id,
      );
      return Promise.resolve(
        result(envelope.id, { provider_id: envelope.params.provider_id }),
      );
    }
    case "ai.providers.set_secret": {
      const existing = aiProviders.find(
        (provider) => provider.provider_id === envelope.params.provider_id,
      );
      if (existing === undefined) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The AI provider does not exist"),
          ),
        );
      }
      if (envelope.params.secret.length === 0) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("INVALID_ARGUMENT", "The key must not be empty"),
          ),
        );
      }
      aiProviders = aiProviders.map((provider) =>
        provider.provider_id === existing.provider_id
          ? { ...provider, has_secret: true, updated_at: Date.now() }
          : provider,
      );
      return Promise.resolve(
        result(envelope.id, {
          provider_id: existing.provider_id,
          has_secret: true,
        }),
      );
    }
    case "ai.providers.test": {
      const existing = aiProviders.find(
        (provider) => provider.provider_id === envelope.params.provider_id,
      );
      if (existing === undefined) {
        return Promise.resolve(
          mockErrorEnvelope(
            envelope.id,
            new MockRpcError("NOT_FOUND", "The AI provider does not exist"),
          ),
        );
      }
      return Promise.resolve(
        result(envelope.id, {
          provider_id: existing.provider_id,
          ok: true,
          models: [existing.default_model],
          duration_ms: 12,
        }),
      );
    }
    case "ai.prepare_context": {
      try {
        return Promise.resolve(
          result(
            envelope.id,
            prepareMockContext(envelope.params.provider_id, envelope.params.files),
          ),
        );
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "ai.chat": {
      try {
        return Promise.resolve(result(envelope.id, startMockChat(envelope.params)));
      } catch (reason) {
        return Promise.resolve(mockErrorEnvelope(envelope.id, reason));
      }
    }
    case "ai.cancel": {
      const pending = pendingChats.get(envelope.params.request_id);
      if (pending === undefined) {
        return Promise.resolve(
          result(envelope.id, { request_id: envelope.params.request_id, cancelled: false }),
        );
      }
      pending.cancelled = true;
      for (const timer of pending.timers) {
        clearTimeout(timer);
      }
      pendingChats.delete(envelope.params.request_id);
      emitMockEvent({
        event: "ai.error",
        request_id: envelope.params.request_id,
        code: "CANCELLED",
        message: "The request was cancelled",
      });
      return Promise.resolve(
        result(envelope.id, { request_id: envelope.params.request_id, cancelled: true }),
      );
    }
    default:
      return Promise.resolve(error(envelope.id, `No mock fixture for ${envelope.method}`));
  }
}
