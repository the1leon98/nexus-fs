import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { ReactNode } from "react";
import type {
  OperationDetailDto,
  OperationSummaryDto,
} from "../generated/protocol";
import { listenNexusEvents } from "../lib/events";
import { describeOperationError } from "../lib/operationText";
import { nexusCall } from "../lib/nexus";

/** How many history entries Activity and Home show. */
const HISTORY_LIMIT = 100;
/** Bundles the refresh after several watcher events into one request. */
const REFRESH_DELAY_MS = 250;

export interface OperationsValue {
  /** Operations from `ops.history`, newest first. */
  readonly history: readonly OperationSummaryDto[];
  readonly loading: boolean;
  readonly error: string | null;
  /** Bumped after a recorded or undone operation, so lists reload their folder. */
  readonly revision: number;
  /**
   * The newest operation that this window performed and that can still be undone.
   *
   * Ctrl+Z uses only this one: it never undoes an operation of another session or another caller
   * (task S5-10).
   */
  readonly lastSessionOperation: OperationSummaryDto | null;
  readonly refresh: () => Promise<void>;
  /** Remembers a finished operation of this window and adds it to the history. */
  readonly record: (opId: string) => Promise<OperationDetailDto | null>;
  /** Runs `ops.undo`; throws the protocol error so the caller can explain it. */
  readonly undo: (opId: string) => Promise<void>;
}

const OperationsContext = createContext<OperationsValue | null>(null);

function sortNewestFirst(
  entries: readonly OperationSummaryDto[],
): OperationSummaryDto[] {
  return [...entries].sort((left, right) => right.created_at - left.created_at);
}

/** Loads the operation history and shares the undo state of this window (S5-10). */
export function OperationsProvider({ children }: { readonly children: ReactNode }) {
  const [history, setHistory] = useState<readonly OperationSummaryDto[]>([]);
  const [session, setSession] = useState<readonly OperationSummaryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const request = useRef(0);

  const refresh = useCallback(async () => {
    const requestId = request.current + 1;
    request.current = requestId;
    try {
      const result = await nexusCall({
        method: "ops.history",
        params: { limit: HISTORY_LIMIT },
      });
      if (request.current === requestId) {
        setHistory(result.operations);
        setError(null);
      }
    } catch (reason) {
      if (request.current === requestId) {
        setError(describeOperationError(reason));
      }
    } finally {
      if (request.current === requestId) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // A change of the index can mean that another window or an outside program changed something.
  // The history is reloaded, but the session list stays untouched: Ctrl+Z must keep undoing only
  // this window's last change.
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let unlisten: (() => void) | undefined;
    void listenNexusEvents((event) => {
      if (!active || event.event !== "index.changed") {
        return;
      }
      if (timer !== null) {
        clearTimeout(timer);
      }
      timer = setTimeout(() => {
        timer = null;
        void refresh();
      }, REFRESH_DELAY_MS);
    })
      .then((stop) => {
        if (active) {
          unlisten = stop;
        } else {
          stop();
        }
      })
      .catch(() => {
        // Without the event channel the history still reloads after an operation.
      });
    return () => {
      active = false;
      if (timer !== null) {
        clearTimeout(timer);
      }
      unlisten?.();
    };
  }, [refresh]);

  const record = useCallback(
    async (opId: string): Promise<OperationDetailDto | null> => {
      setRevision((current) => current + 1);
      try {
        const result = await nexusCall({
          method: "ops.get",
          params: { op_id: opId },
        });
        const detail = result.operation;
        const summary: OperationSummaryDto = {
          op_id: detail.op_id,
          kind: detail.kind,
          status: detail.status,
          summary: detail.summary,
          principal: detail.principal,
          created_at: detail.created_at,
          started_at: detail.started_at,
          finished_at: detail.finished_at,
          error_code: detail.error_code,
          root_id: detail.root_id,
          undo_of: detail.undo_of,
          undone_by: detail.undone_by,
        };
        setSession((current) =>
          sortNewestFirst([
            summary,
            ...current.filter((entry) => entry.op_id !== summary.op_id),
          ]),
        );
        setHistory((current) =>
          sortNewestFirst([
            summary,
            ...current.filter((entry) => entry.op_id !== summary.op_id),
          ]),
        );
        void refresh();
        return detail;
      } catch {
        void refresh();
        return null;
      }
    },
    [refresh],
  );

  const undo = useCallback(
    async (opId: string) => {
      await nexusCall({ method: "ops.undo", params: { op_id: opId } });
      setSession((current) =>
        current.filter((entry) => entry.op_id !== opId),
      );
      setRevision((current) => current + 1);
      await refresh();
    },
    [refresh],
  );

  const lastSessionOperation = useMemo(() => {
    const candidates = session.filter(
      (entry) =>
        entry.status === "succeeded" &&
        entry.kind !== "undo" &&
        (entry.undone_by === null || entry.undone_by === undefined),
    );
    return candidates[0] ?? null;
  }, [session]);

  const value = useMemo<OperationsValue>(
    () => ({
      history,
      loading,
      error,
      revision,
      lastSessionOperation,
      refresh,
      record,
      undo,
    }),
    [
      error,
      history,
      lastSessionOperation,
      loading,
      record,
      refresh,
      revision,
      undo,
    ],
  );

  return (
    <OperationsContext.Provider value={value}>{children}</OperationsContext.Provider>
  );
}

/** Reads the shared operations state; must be used below `OperationsProvider`. */
export function useOperations(): OperationsValue {
  const value = useContext(OperationsContext);
  if (value === null) {
    throw new Error("useOperations must be used inside OperationsProvider");
  }
  return value;
}
