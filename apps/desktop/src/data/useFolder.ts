import { useCallback, useEffect, useRef, useState } from "react";
import type {
  FileEntryDto,
  FileMetadataDto,
  FileSort,
  FilesListResult,
  SortOrder,
} from "../generated/protocol";
import { listenNexusEvents } from "../lib/events";
import { nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";

/** Page size used by the Explorer; the core allows 1 to 1000 entries. */
export const FOLDER_PAGE_SIZE = 500;
/** Largest page the core returns (`files.list` limit). */
const MAX_PAGE_SIZE = 1000;

export interface FolderState {
  readonly items: readonly FileEntryDto[];
  readonly folders: number;
  readonly files: number;
  readonly skipped: number;
  readonly nextCursor: string | null;
  readonly indexFreshAt: number | null;
  readonly loading: boolean;
  readonly loadingMore: boolean;
  readonly error: string | null;
  readonly loadMore: () => void;
  readonly reload: () => void;
}

function emptyState(): Omit<FolderState, "loadMore" | "reload"> {
  return {
    items: [],
    folders: 0,
    files: 0,
    skipped: 0,
    nextCursor: null,
    indexFreshAt: null,
    loading: false,
    loadingMore: false,
    error: null,
  };
}

/**
 * Loads one folder directly from the core (index follows in Sprint 3).
 *
 * Sorting and paging happen in the core. `loadMore` appends the next cursor page; a new sort, root
 * or folder starts again from the first page and invalidates every response still in flight.
 */
export function useFolder(
  rootId: string | null,
  relPath: string,
  sort: FileSort,
  order: SortOrder,
): FolderState {
  const [state, setState] =
    useState<Omit<FolderState, "loadMore" | "reload">>(emptyState);
  const request = useRef(0);
  const [reloadToken, setReloadToken] = useState(0);
  const moreInFlight = useRef(false);
  /** Number of entries currently shown, so a live refresh can load the same amount again. */
  const loadedCount = useRef(0);

  const applyPage = useCallback(
    (result: FilesListResult, append: boolean, requestId: number) => {
      if (request.current !== requestId) {
        return;
      }
      setState((current) => {
        const items = append
          ? [...current.items, ...result.items]
          : result.items;
        loadedCount.current = items.length;
        return {
          items,
          folders: result.folders,
          files: result.files,
          skipped: result.skipped,
          nextCursor: result.next_cursor ?? null,
          indexFreshAt: result.index_fresh_at ?? null,
          loading: false,
          loadingMore: false,
          error: null,
        };
      });
      moreInFlight.current = false;
    },
    [],
  );

  useEffect(() => {
    const requestId = request.current + 1;
    request.current = requestId;
    moreInFlight.current = false;

    if (rootId === null) {
      setState(emptyState());
      return;
    }

    loadedCount.current = 0;
    setState({ ...emptyState(), loading: true });
    void nexusCall({
      method: "files.list",
      params: {
        root_id: rootId,
        rel_path: relPath,
        sort,
        order,
        limit: FOLDER_PAGE_SIZE,
      },
    })
      .then((result) => applyPage(result, false, requestId))
      .catch((reason: unknown) => {
        if (request.current === requestId) {
          setState((current) => ({
            ...current,
            loading: false,
            loadingMore: false,
            error: describeError(reason),
          }));
        }
      });
  }, [applyPage, order, reloadToken, relPath, rootId, sort]);

  /**
   * Loads the open folder again without clearing it: the current entries stay visible until the
   * new ones arrive, so the scroll position and the selection (kept by the page) stay. As many
   * entries as are shown are requested again, at most one core page of 1000.
   */
  const refresh = useCallback(() => {
    if (rootId === null) {
      return;
    }
    const requestId = request.current + 1;
    request.current = requestId;
    moreInFlight.current = false;
    const limit = Math.min(
      Math.max(loadedCount.current, FOLDER_PAGE_SIZE),
      MAX_PAGE_SIZE,
    );
    void nexusCall({
      method: "files.list",
      params: { root_id: rootId, rel_path: relPath, sort, order, limit },
    })
      .then((result) => applyPage(result, false, requestId))
      .catch(() => {
        // The shown entries stay; the next change or an explicit reload tries again.
        if (request.current === requestId) {
          setState((current) => ({ ...current, loadingMore: false }));
        }
      });
  }, [applyPage, order, relPath, rootId, sort]);
  const refreshRef = useRef(refresh);
  useEffect(() => {
    refreshRef.current = refresh;
  }, [refresh]);

  // A live `index.changed` for the open folder refreshes it in place.
  useEffect(() => {
    if (rootId === null) {
      return;
    }
    let active = true;
    let unlisten: (() => void) | undefined;

    void listenNexusEvents((event) => {
      if (
        active &&
        event.event === "index.changed" &&
        event.root_id === rootId &&
        event.rel_path === relPath
      ) {
        refreshRef.current();
      }
    })
      .then((stop) => {
        if (active) {
          unlisten = stop;
        } else {
          stop();
        }
      })
      .catch(() => {
        // Without the event channel the folder still loads on open and on an explicit reload.
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [relPath, rootId]);

  const loadMore = useCallback(() => {
    const cursor = state.nextCursor;
    if (
      rootId === null ||
      cursor === null ||
      state.loading ||
      moreInFlight.current
    ) {
      return;
    }

    const requestId = request.current;
    moreInFlight.current = true;
    setState((current) => ({ ...current, loadingMore: true }));
    void nexusCall({
      method: "files.list",
      params: {
        root_id: rootId,
        rel_path: relPath,
        sort,
        order,
        limit: FOLDER_PAGE_SIZE,
        cursor,
      },
    })
      .then((result) => applyPage(result, true, requestId))
      .catch((reason: unknown) => {
        moreInFlight.current = false;
        if (request.current === requestId) {
          setState((current) => ({
            ...current,
            loadingMore: false,
            error: describeError(reason),
          }));
        }
      });
  }, [
    applyPage,
    order,
    relPath,
    rootId,
    sort,
    state.loading,
    state.nextCursor,
  ]);

  const reload = useCallback(() => setReloadToken((token) => token + 1), []);

  return { ...state, loadMore, reload };
}

export interface MetadataState {
  readonly metadata: FileMetadataDto | null;
  readonly loading: boolean;
  readonly error: string | null;
}

/** Loads `files.get_metadata` for the selected row, without hashing the whole file. */
export function useFileMetadata(
  rootId: string | null,
  relPath: string | null,
  revision = 0,
): MetadataState {
  const [state, setState] = useState<MetadataState>({
    metadata: null,
    loading: false,
    error: null,
  });
  const request = useRef(0);

  useEffect(() => {
    const requestId = request.current + 1;
    request.current = requestId;

    if (rootId === null || relPath === null || relPath.length === 0) {
      setState({ metadata: null, loading: false, error: null });
      return;
    }

    setState({ metadata: null, loading: true, error: null });
    void nexusCall({
      method: "files.get_metadata",
      params: {
        target: { root_id: rootId, rel_path: relPath },
        include_hash: false,
      },
    })
      .then((metadata) => {
        if (request.current === requestId) {
          setState({ metadata, loading: false, error: null });
        }
      })
      .catch((reason: unknown) => {
        if (request.current === requestId) {
          setState({
            metadata: null,
            loading: false,
            error: describeError(reason),
          });
        }
      });
  }, [relPath, revision, rootId]);

  return state;
}
