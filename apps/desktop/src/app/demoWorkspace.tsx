import { createContext, useCallback, useContext, useMemo, useState } from "react";
import type { ReactNode } from "react";
import type { ApprovalData, FileEntry } from "../demo/demoData";
import { demoApprovals } from "../demo/demoData";

/**
 * Demo workspace state shared between the views and the status bar.
 *
 * The selection lives in the Explorer and the pending approvals in the Activity view; the status
 * bar reports both. Keeping the state in one place lets the counters follow user actions without a
 * backend. Everything here is presentation-only demo data (Sprint 1).
 */
interface DemoWorkspaceValue {
  /** Files currently selected in the Explorer (empty outside the Explorer). */
  readonly selectedFiles: readonly FileEntry[];
  /** Pending agent proposals shown in the Activity view. */
  readonly approvals: readonly ApprovalData[];
  readonly setSelectedFiles: (files: readonly FileEntry[]) => void;
  readonly setApprovals: (approvals: readonly ApprovalData[]) => void;
}

const DemoWorkspaceContext = createContext<DemoWorkspaceValue | null>(null);

/** Provides the shared demo state to the shell, its pages and the status bar. */
export function DemoWorkspaceProvider({ children }: { readonly children: ReactNode }) {
  const [selectedFiles, setSelectedFilesState] = useState<readonly FileEntry[]>([]);
  const [approvals, setApprovalsState] = useState<readonly ApprovalData[]>(demoApprovals);

  const setSelectedFiles = useCallback((files: readonly FileEntry[]) => {
    setSelectedFilesState(files);
  }, []);

  const setApprovals = useCallback((next: readonly ApprovalData[]) => {
    setApprovalsState(next);
  }, []);

  const value = useMemo<DemoWorkspaceValue>(
    () => ({ selectedFiles, approvals, setSelectedFiles, setApprovals }),
    [selectedFiles, approvals, setSelectedFiles, setApprovals],
  );

  return <DemoWorkspaceContext.Provider value={value}>{children}</DemoWorkspaceContext.Provider>;
}

/** Reads the shared demo state; must be used below `DemoWorkspaceProvider`. */
export function useDemoWorkspace(): DemoWorkspaceValue {
  const value = useContext(DemoWorkspaceContext);
  if (value === null) {
    throw new Error("useDemoWorkspace must be used inside DemoWorkspaceProvider");
  }
  return value;
}
