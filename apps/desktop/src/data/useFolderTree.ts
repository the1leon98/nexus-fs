import { useCallback, useEffect, useRef, useState } from "react";
import type { FileEntryDto, FilesListResult } from "../generated/protocol";
import { nexusCall } from "../lib/nexus";

/** Sidebar folder tree state for the current storage area (S4-07). */
export interface FolderTreeState {
  readonly childrenOf: (relPath: string) => readonly FileEntryDto[] | undefined;
  readonly countOf: (relPath: string) => number | undefined;
  readonly isExpanded: (relPath: string) => boolean;
  readonly toggle: (relPath: string) => void;
  readonly loading: boolean;
}

const MAX_CONCURRENT_FOLDERS = 8;
const EMPTY_CHILDREN: Readonly<Record<string, readonly FileEntryDto[]>> = {};
const EMPTY_COUNTS: Readonly<Record<string, number>> = {};

interface LoadedTree {
  readonly key: string;
  readonly children: Readonly<Record<string, readonly FileEntryDto[]>>;
  readonly counts: Readonly<Record<string, number>>;
}

/** One queued counter-pill request; resolved or rejected when its `files.list` returns. */
interface CountJob {
  readonly slot: string;
  readonly loadKey: string;
  readonly rootId: string;
  readonly relPath: string;
  readonly resolve: (result: FilesListResult) => void;
  readonly reject: (reason: unknown) => void;
}

/**
 * Loads the subfolders of the current storage area on first use and each expanded folder later.
 *
 * Every expanded folder needs two light calls: one with `filter.kind = folder` for the tree and one
 * with `limit: 1` for the counter pill. The ancestors of the open folder are always expanded. Data
 * is keyed by root and revision, so a colour or tag change can never mix two tree generations.
 */
export function useFolderTree(
  rootId: string | null,
  currentRelPath: string,
  revision: number,
): FolderTreeState {
  const key = `${rootId ?? ""}\u0000${revision}`;
  const [loaded, setLoaded] = useState<LoadedTree>({ key: "", children: {}, counts: {} });
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(() => new Set([""]));
  const [loading, setLoading] = useState(false);
  const inFlight = useRef(new Set<string>());
  const countInFlight = useRef(new Set<string>());
  const countQueue = useRef<CountJob[]>([]);
  const countActive = useRef(0);
  const keyRef = useRef(key);
  keyRef.current = key;

  // Counter pills share one queue, so even a folder with thousands of subfolders never starts
  // more than MAX_CONCURRENT_FOLDERS `files.list` calls at once (S4-09 review, finding 2).
  function pumpCounts(): void {
    while (countActive.current < MAX_CONCURRENT_FOLDERS && countQueue.current.length > 0) {
      const job = countQueue.current.shift()!;
      countActive.current += 1;
      countInFlight.current.add(job.slot);
      void nexusCall({
        method: "files.list",
        params: { root_id: job.rootId, rel_path: job.relPath, limit: 1 },
      })
        .then(job.resolve, job.reject)
        .finally(() => {
          countActive.current -= 1;
          countInFlight.current.delete(job.slot);
          pumpCounts();
        });
    }
  }

  function requestCount(
    loadKey: string,
    rootId: string,
    relPath: string,
  ): Promise<FilesListResult> {
    const slot = `${loadKey}\u0000count\u0000${relPath}`;
    countInFlight.current.add(slot);
    return new Promise<FilesListResult>((resolve, reject) => {
      countQueue.current.push({ slot, loadKey, rootId, relPath, resolve, reject });
      pumpCounts();
    });
  }

  const children = loaded.key === key ? loaded.children : EMPTY_CHILDREN;
  const counts = loaded.key === key ? loaded.counts : EMPTY_COUNTS;

  // A new storage area starts with a collapsed tree; a reload keeps the open levels.
  const rootRef = useRef(rootId);
  useEffect(() => {
    if (rootRef.current !== rootId) {
      rootRef.current = rootId;
      setExpanded(new Set([""]));
      inFlight.current.clear();
    }
  }, [rootId]);

  useEffect(() => {
    const prefixes: string[] = [""];
    if (currentRelPath.length > 0) {
      const parts = currentRelPath.split("\\").filter(Boolean);
      let prefix = "";
      for (const part of parts) {
        prefix = prefix.length === 0 ? part : `${prefix}\\${part}`;
        prefixes.push(prefix);
      }
    }
    setExpanded((current) => {
      let changed = false;
      const next = new Set(current);
      for (const prefix of prefixes) {
        if (!next.has(prefix)) {
          next.add(prefix);
          changed = true;
        }
      }
      return changed ? next : current;
    });
  }, [currentRelPath]);

  useEffect(() => {
    if (rootId === null) {
      setLoading(false);
      return;
    }
    const loadKey = key;
    const missing = [...expanded]
      .filter((relPath) => children[relPath] === undefined)
      .filter((relPath) => !inFlight.current.has(`${loadKey}\u0000${relPath}`));
    if (missing.length === 0) {
      setLoading(false);
      return;
    }

    let next = 0;
    setLoading(true);

    async function loadNext(): Promise<void> {
      while (next < missing.length) {
        const relPath = missing[next]!;
        next += 1;
        const slot = `${loadKey}\u0000${relPath}`;
        if (inFlight.current.has(slot)) {
          continue;
        }
        inFlight.current.add(slot);
        const [folders, count] = await Promise.allSettled([
          nexusCall({
            method: "files.list",
            params: {
              root_id: rootId as string,
              rel_path: relPath,
              filter: { kind: "folder" },
              sort: "name",
              order: "asc",
              limit: 1000,
            },
          }),
          requestCount(loadKey, rootId as string, relPath),
        ]);
        inFlight.current.delete(slot);
        if (keyRef.current !== loadKey) {
          return;
        }
        const childFolders = folders.status === "fulfilled" ? folders.value.items : [];
        setLoaded((current) => {
          const base: LoadedTree =
            current.key === loadKey ? current : { key: loadKey, children: {}, counts: {} };
          return {
            key: loadKey,
            children: {
              ...base.children,
              [relPath]: childFolders,
            },
            counts: {
              ...base.counts,
              [relPath]:
                count.status === "fulfilled" ? count.value.folders + count.value.files : 0,
            },
          };
        });

        // Load the counter pill of every subfolder right away, so a collapsed folder already
        // shows its count like the reference (S4-07 review, finding 3).
        for (const child of childFolders) {
          if (counts[child.rel_path] !== undefined) {
            continue;
          }
          const childSlot = `${loadKey}\u0000count\u0000${child.rel_path}`;
          if (countInFlight.current.has(childSlot)) {
            continue;
          }
          void requestCount(loadKey, rootId as string, child.rel_path)
            .then((result) => {
              if (keyRef.current !== loadKey) {
                return;
              }
              setLoaded((current) =>
                current.key === loadKey
                  ? {
                      ...current,
                      counts: {
                        ...current.counts,
                        [child.rel_path]: result.folders + result.files,
                      },
                    }
                  : current,
              );
            })
            .catch(() => {
              // A folder that cannot be counted keeps the pill empty.
            })
            .finally(() => {
              countInFlight.current.delete(childSlot);
            });
        }
      }
    }

    const workers = Array.from(
      { length: Math.min(MAX_CONCURRENT_FOLDERS, missing.length) },
      () => loadNext(),
    );
    void Promise.all(workers).finally(() => {
      if (keyRef.current === loadKey) {
        setLoading(false);
      }
    });
  }, [children, counts, expanded, key, rootId]);

  const toggle = useCallback((relPath: string) => {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(relPath)) {
        next.delete(relPath);
      } else {
        next.add(relPath);
      }
      return next;
    });
  }, []);

  const childrenOf = useCallback((relPath: string) => children[relPath], [children]);
  const countOf = useCallback((relPath: string) => counts[relPath], [counts]);
  const isExpanded = useCallback((relPath: string) => expanded.has(relPath), [expanded]);

  return { childrenOf, countOf, isExpanded, toggle, loading };
}
