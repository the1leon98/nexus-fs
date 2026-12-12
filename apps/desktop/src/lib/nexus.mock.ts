import type {
  Event,
  FileEntryDto,
  PinnedEntryDto,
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
import eventSchedule from "../../e2e/fixtures/events.json";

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
  return () => {
    eventListeners.delete(listener);
  };
}

let roots: RootDto[] = [...baseRoots];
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
  return {
    items: items.map(enrich),
    folders,
    files,
    next_cursor: null,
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
    created_at: 1796544000000,
  };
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
    case "files.list":
      return Promise.resolve(
        result(
          envelope.id,
          listFolder(envelope.params.rel_path ?? "", envelope.params.filter),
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
      return Promise.resolve(error(envelope.id, "The fixture only knows root-relative targets."));
    }
    case "files.open_external":
      return Promise.resolve(result(envelope.id, {}));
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
    default:
      return Promise.resolve(error(envelope.id, `No mock fixture for ${envelope.method}`));
  }
}
