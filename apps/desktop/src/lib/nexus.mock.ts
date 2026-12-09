import type { Event, FileEntryDto, RpcRequest, RootDto } from "../generated/protocol";
import systemStatus from "../../e2e/fixtures/system-status.json";
import rootsFixture from "../../e2e/fixtures/roots-list.json";
import filesFixture from "../../e2e/fixtures/files-list.json";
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

function listFolder(relPath: string): unknown {
  const items = listings[relPath] ?? [];
  const folders = items.filter((entry) => entry.kind === "folder").length;
  const files = items.filter((entry) => entry.kind !== "folder").length;
  return {
    items,
    folders,
    files,
    next_cursor: null,
    index_fresh_at: null,
    skipped: 0,
  };
}

function getMetadata(rootId: string, relPath: string): unknown | null {
  const root = roots.find((entry) => entry.root_id === rootId);
  const entry = findEntry(relPath);
  if (root === undefined || entry === undefined) {
    return null;
  }
  return {
    entry,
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
      return Promise.resolve(result(envelope.id, listFolder(envelope.params.rel_path ?? "")));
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
    default:
      return Promise.resolve(error(envelope.id, `No mock fixture for ${envelope.method}`));
  }
}
