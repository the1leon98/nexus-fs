import { useEffect, useState } from "react";
import type { Event, IndexStatusInfo } from "../generated/protocol";
import { listenNexusEvents } from "../lib/events";
import { nexusCall } from "../lib/nexus";

/** Progress of one root, as reported by `index.progress`. */
interface RootProgress {
  readonly folders: number;
  readonly files: number;
  readonly done: boolean;
}

interface IndexState {
  /** Aggregated status from `system.status`, used until the first progress event arrives. */
  readonly initial: IndexStatusInfo | null;
  readonly roots: Readonly<Record<string, RootProgress>>;
  readonly lastIndexedAt: number | null;
}

/** What the status bar shows about the index (UI_SPEC.md 3.4). */
export interface IndexStatus {
  /** Whether any index information is known yet. */
  readonly known: boolean;
  readonly scanning: boolean;
  readonly folders: number;
  readonly files: number;
  /** When the last run finished, in Unix milliseconds, or `null` while scanning. */
  readonly lastIndexedAt: number | null;
}

const EMPTY: IndexState = { initial: null, roots: {}, lastIndexedAt: null };

function withProgress(state: IndexState, event: Extract<Event, { event: "index.progress" }>): IndexState {
  const roots = {
    ...state.roots,
    [event.root_id]: { folders: event.folders, files: event.files, done: event.done },
  };
  const allDone = Object.values(roots).every((progress) => progress.done);
  return {
    initial: state.initial,
    roots,
    lastIndexedAt: allDone ? Date.now() : null,
  };
}

/**
 * Follows the index progress through `system.status` and the `index.progress` events.
 *
 * Progress is kept per root so several storage areas can run at the same time; the bar shows the
 * sum. A finished run shows "Indexed" with the end of the last successful run. That time comes
 * from the `scan_runs` table (`last_finished_at`), so it is the real time of the run and not the
 * moment the app was opened (S4-00).
 */
export function useIndexStatus(): IndexStatus {
  const [state, setState] = useState<IndexState>(EMPTY);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    /** Takes the end of the last successful run from the core, which reads it from `scan_runs`. */
    const loadFinishedAt = (): void => {
      void nexusCall({ method: "system.status", params: {} })
        .then((result) => {
          const finished = result.index?.last_finished_at;
          if (!active || finished == null || result.index?.scanning === true) {
            return;
          }
          setState((current) => ({ ...current, lastIndexedAt: finished }));
        })
        .catch(() => {
          // The bar keeps the local time; the core itself reports connection problems elsewhere.
        });
    };

    void nexusCall({ method: "system.status", params: {} })
      .then((result) => {
        if (!active || result.index == null) {
          return;
        }
        setState((current) => ({
          ...current,
          initial: result.index ?? null,
          lastIndexedAt:
            result.index?.scanning === true
              ? null
              : (result.index?.last_finished_at ?? null),
        }));
      })
      .catch(() => {
        // The bar keeps "Not indexed yet"; the core itself reports connection problems elsewhere.
      });

    void listenNexusEvents((event) => {
      if (!active || event.event !== "index.progress") {
        return;
      }
      setState((current) => withProgress(current, event));
      if (event.done) {
        loadFinishedAt();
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
        // Without the event channel the bar still gets the snapshot from `system.status`.
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const progress = Object.values(state.roots);
  if (progress.length > 0) {
    return {
      known: true,
      scanning: progress.some((entry) => !entry.done),
      folders: progress.reduce((sum, entry) => sum + entry.folders, 0),
      files: progress.reduce((sum, entry) => sum + entry.files, 0),
      lastIndexedAt: state.lastIndexedAt,
    };
  }

  const initial = state.initial;
  return {
    known: initial !== null,
    scanning: initial?.scanning ?? false,
    folders: initial?.folders ?? 0,
    files: initial?.files ?? 0,
    lastIndexedAt: state.lastIndexedAt,
  };
}
