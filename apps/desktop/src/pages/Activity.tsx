import { useState } from "react";
import { Undo2 } from "lucide-react";
import type { HistoryEntry } from "../demo/demoData";
import { HistoryList, type HistoryFilter } from "../components/HistoryList";
import { Toast } from "../components/Toast";

interface ToastState {
  readonly message: string;
  readonly tone: "success" | "info";
}

/**
 * Activity stays honest until Sprint 6: approvals and the history come from the core then, so the
 * view shows empty states instead of invented agent proposals.
 */
export function ActivityPage() {
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [toast, setToast] = useState<ToastState | null>(null);
  const history: readonly HistoryEntry[] = [];

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
            Activity
          </h1>
          <p className="m-0 mt-1 text-base text-text-subtle">
            Every change by you and your agents. Each one can be undone.
          </p>
        </div>
        <button
          type="button"
          onClick={() => setToast({ message: "Available in a later version", tone: "info" })}
          className="flex h-8 flex-none items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <Undo2 size={14} strokeWidth={1.75} aria-hidden="true" />
          Undo last
          <kbd className="rounded-xs border border-border-strong bg-surface-panel px-1 text-xs leading-4 text-text-muted">
            Ctrl Z
          </kbd>
        </button>
      </div>

      <div className="mb-3 mt-6 flex items-center gap-2">
        <h2 className="m-0 text-lg font-semibold text-text-primary">Waiting for your approval</h2>
        <span
          aria-label="0 pending approvals"
          className="rounded-xs bg-surface-hover px-1.5 py-0.5 text-sm text-text-faint"
        >
          0
        </span>
      </div>

      <div className="rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-8 text-center text-base text-text-placeholder">
        Nothing waiting for your approval. Approvals arrive in Sprint 6.
      </div>

      <div className="mt-7">
        <HistoryList
          entries={history}
          filter={filter}
          onFilterChange={setFilter}
          onUndo={() => setToast({ message: "Available in a later version", tone: "info" })}
        />
      </div>

      {toast ? <Toast message={toast.message} tone={toast.tone} /> : null}
    </div>
  );
}
