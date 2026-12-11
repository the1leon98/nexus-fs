import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";
import type { ReactNode } from "react";
import type {
  PinnedEntryDto,
  RecentEntryDto,
  TagDto,
  UiColor,
} from "../generated/protocol";
import { describeError } from "../lib/errors";
import { listenNexusEvents } from "../lib/events";
import { nexusCall } from "../lib/nexus";

/** A folder or file below a storage root. */
export interface UiTarget {
  readonly root_id: string;
  readonly rel_path: string;
}

/** Pins, recent folders, tags and folder colours shared by sidebar, Home and Explorer (S4-07). */
export interface UiDataValue {
  readonly pins: readonly PinnedEntryDto[];
  readonly recent: readonly RecentEntryDto[];
  readonly tags: readonly TagDto[];
  readonly loading: boolean;
  readonly error: string | null;
  /** Bumped after a change that affects folder listings (colour, tags). */
  readonly revision: number;
  readonly reload: () => Promise<void>;
  readonly addPin: (
    target: UiTarget,
    placement?: "home" | "sidebar" | "both",
  ) => Promise<void>;
  readonly removePin: (target: UiTarget) => Promise<void>;
  readonly setAppearance: (target: UiTarget, color: UiColor) => Promise<void>;
  readonly createTag: (name: string, color?: string | null) => Promise<TagDto>;
  readonly assignTag: (
    tagId: string,
    targets: readonly UiTarget[],
  ) => Promise<number>;
  readonly unassignTag: (
    tagId: string,
    targets: readonly UiTarget[],
  ) => Promise<number>;
  readonly touchRecent: (target: UiTarget) => Promise<void>;
}

const UiDataContext = createContext<UiDataValue | null>(null);

function targetOf(entry: { root_id: string; rel_path: string }): UiTarget {
  return { root_id: entry.root_id, rel_path: entry.rel_path };
}

function sameTarget(a: UiTarget, b: UiTarget): boolean {
  return a.root_id === b.root_id && a.rel_path === b.rel_path;
}

function sortTags(tags: readonly TagDto[]): TagDto[] {
  return [...tags].sort((a, b) =>
    a.name.localeCompare(b.name, "en", { sensitivity: "base" }),
  );
}

/** Loads and changes the NEXUS-owned UI data (`tags.*`, `ui.*`). */
/** Wait after the last index change before pins and recent folders are reloaded. */
const UI_REFRESH_DELAY_MS = 300;

export function UiDataProvider({ children }: { readonly children: ReactNode }) {
  const [pins, setPins] = useState<readonly PinnedEntryDto[]>([]);
  const [recent, setRecent] = useState<readonly RecentEntryDto[]>([]);
  const [tags, setTags] = useState<readonly TagDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);

  const loadPins = useCallback(async () => {
    const result = await nexusCall({ method: "ui.pins.list", params: {} });
    setPins(result.pins);
  }, []);

  const loadRecent = useCallback(async () => {
    const result = await nexusCall({
      method: "ui.recent.list",
      params: { limit: 12 },
    });
    setRecent(result.entries);
  }, []);

  const loadTags = useCallback(async () => {
    const result = await nexusCall({ method: "tags.list", params: {} });
    setTags(sortTags(result.tags));
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    const results = await Promise.allSettled([
      loadPins(),
      loadRecent(),
      loadTags(),
    ]);
    const failure = results.find((result) => result.status === "rejected");
    setError(
      failure?.status === "rejected" ? describeError(failure.reason) : null,
    );
    setLoading(false);
  }, [loadPins, loadRecent, loadTags]);

  useEffect(() => {
    void reload();
  }, [reload]);

  // A folder renamed or moved outside the app keeps its pin and recent entry (D-140), but under a
  // new path: reload both lists shortly after the index changed, so Home and Favorites show it
  // without a restart. Several events are bundled into one reload; Explorer listings are not
  // reloaded here (no revision bump).
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let unlisten: (() => void) | null = null;
    void listenNexusEvents((event) => {
      if (!active || event.event !== "index.changed") {
        return;
      }
      if (timer !== null) {
        clearTimeout(timer);
      }
      timer = setTimeout(() => {
        timer = null;
        void Promise.allSettled([loadPins(), loadRecent()]);
      }, UI_REFRESH_DELAY_MS);
    }).then((stop) => {
      if (active) {
        unlisten = stop;
      } else {
        stop();
      }
    });
    return () => {
      active = false;
      if (timer !== null) {
        clearTimeout(timer);
      }
      unlisten?.();
    };
  }, [loadPins, loadRecent]);

  const addPin = useCallback(
    async (
      target: UiTarget,
      placement: "home" | "sidebar" | "both" = "both",
    ) => {
      try {
        await nexusCall({
          method: "ui.pins.add",
          params: { target, placement },
        });
        await loadPins();
        setError(null);
      } catch (reason) {
        setError(describeError(reason));
        throw reason;
      }
    },
    [loadPins],
  );

  const removePin = useCallback(async (target: UiTarget) => {
    try {
      await nexusCall({ method: "ui.pins.remove", params: { target } });
      setPins((current) => current.filter((pin) => !sameTarget(pin, target)));
      setError(null);
    } catch (reason) {
      setError(describeError(reason));
      throw reason;
    }
  }, []);

  const setAppearance = useCallback(
    async (target: UiTarget, color: UiColor) => {
      try {
        await nexusCall({
          method: "ui.appearance.set",
          params: { target, color },
        });
        setRevision((current) => current + 1);
        setError(null);
      } catch (reason) {
        setError(describeError(reason));
        throw reason;
      }
    },
    [],
  );

  const createTag = useCallback(async (name: string, color?: string | null) => {
    try {
      const result = await nexusCall({
        method: "tags.create",
        params: color === undefined ? { name } : { name, color },
      });
      setTags((current) => sortTags([...current, result.tag]));
      setError(null);
      return result.tag;
    } catch (reason) {
      setError(describeError(reason));
      throw reason;
    }
  }, []);

  const assignTag = useCallback(
    async (tagId: string, targets: readonly UiTarget[]) => {
      try {
        const result = await nexusCall({
          method: "tags.assign",
          params: { tag_id: tagId, targets: [...targets] },
        });
        setRevision((current) => current + 1);
        setError(null);
        return result.assigned;
      } catch (reason) {
        setError(describeError(reason));
        throw reason;
      }
    },
    [],
  );

  const unassignTag = useCallback(
    async (tagId: string, targets: readonly UiTarget[]) => {
      try {
        const result = await nexusCall({
          method: "tags.unassign",
          params: { tag_id: tagId, targets: [...targets] },
        });
        setRevision((current) => current + 1);
        setError(null);
        return result.removed;
      } catch (reason) {
        setError(describeError(reason));
        throw reason;
      }
    },
    [],
  );

  const touchRecent = useCallback(
    async (target: UiTarget) => {
      try {
        await nexusCall({ method: "ui.recent.touch", params: { target } });
        await loadRecent();
      } catch {
        // Opening a folder must not fail because the recent list could not be written.
      }
    },
    [loadRecent],
  );

  const value = useMemo<UiDataValue>(
    () => ({
      pins,
      recent,
      tags,
      loading,
      error,
      revision,
      reload,
      addPin,
      removePin,
      setAppearance,
      createTag,
      assignTag,
      unassignTag,
      touchRecent,
    }),
    [
      addPin,
      assignTag,
      createTag,
      error,
      loading,
      pins,
      recent,
      reload,
      removePin,
      revision,
      setAppearance,
      tags,
      touchRecent,
      unassignTag,
    ],
  );

  return (
    <UiDataContext.Provider value={value}>{children}</UiDataContext.Provider>
  );
}

/** Reads the UI data; must be used below `UiDataProvider`. */
export function useUiData(): UiDataValue {
  const value = useContext(UiDataContext);
  if (value === null) {
    throw new Error("useUiData must be used inside UiDataProvider");
  }
  return value;
}

/** Target helper for values that carry root and relative path. */
export { targetOf };
