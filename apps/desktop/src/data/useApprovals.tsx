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
  ApprovalDecision,
  ApprovalDto,
  ApprovalsDecideResult,
} from "../generated/protocol";
import { listenNexusEvents } from "../lib/events";
import { describeAgentError } from "../lib/agentText";
import { nexusCall } from "../lib/nexus";
import { useOperations } from "./useOperations";

export interface ApprovalsValue {
  /** Pending approvals from `approvals.list`, oldest first. */
  readonly approvals: readonly ApprovalDto[];
  readonly pendingCount: number;
  readonly loading: boolean;
  readonly error: string | null;
  readonly refresh: () => Promise<void>;
  /** Calls `approvals.decide`; throws the protocol error for the caller to explain. */
  readonly decide: (
    approvalId: string,
    decision: ApprovalDecision,
    note?: string,
  ) => Promise<ApprovalsDecideResult>;
}

const ApprovalsContext = createContext<ApprovalsValue | null>(null);

/** Loads pending approvals and keeps them current with `approval.*` events (S6-07). */
export function ApprovalsProvider({ children }: { readonly children: ReactNode }) {
  const operations = useOperations();
  const [approvals, setApprovals] = useState<readonly ApprovalDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const result = await nexusCall({ method: "approvals.list", params: {} });
      setApprovals(result.approvals);
      setError(null);
    } catch (reason) {
      setError(describeAgentError(reason));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const refreshOperations = operations.refresh;
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listenNexusEvents((event) => {
      if (!active) {
        return;
      }
      if (event.event === "approval.created" || event.event === "approval.decided") {
        void refresh();
      }
      if (event.event === "approval.decided") {
        void refreshOperations();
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
        // Without the event channel the list still refreshes after a decision.
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [refresh, refreshOperations]);

  const decide = useCallback(
    async (
      approvalId: string,
      decision: ApprovalDecision,
      note?: string,
    ): Promise<ApprovalsDecideResult> => {
      const result = await nexusCall({
        method: "approvals.decide",
        params: {
          approval_id: approvalId,
          decision,
          ...(note === undefined ? {} : { note }),
        },
      });
      setApprovals((current) =>
        current.filter((entry) => entry.approval_id !== approvalId),
      );
      await Promise.all([refresh(), operations.refresh()]);
      return result;
    },
    [operations, refresh],
  );

  const value = useMemo<ApprovalsValue>(
    () => ({
      approvals,
      pendingCount: approvals.length,
      loading,
      error,
      refresh,
      decide,
    }),
    [approvals, decide, error, loading, refresh],
  );

  return (
    <ApprovalsContext.Provider value={value}>{children}</ApprovalsContext.Provider>
  );
}

/** Reads the approval state; must be used below `ApprovalsProvider`. */
export function useApprovals(): ApprovalsValue {
  const value = useContext(ApprovalsContext);
  if (value === null) {
    throw new Error("useApprovals must be used inside ApprovalsProvider");
  }
  return value;
}
