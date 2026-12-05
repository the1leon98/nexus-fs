import { useState } from "react";
import { Undo2 } from "lucide-react";
import type { ApprovalData, HistoryEntry } from "../demo/demoData";
import { demoHistory } from "../demo/demoData";
import { ApprovalCard } from "../components/ApprovalCard";
import { HistoryList, type HistoryFilter } from "../components/HistoryList";
import { Toast } from "../components/Toast";
import { useDemoWorkspace } from "../app/demoWorkspace";

interface ToastState {
  readonly message: string;
  readonly tone: "success" | "info";
  readonly actionLabel?: string;
  readonly onAction?: () => void;
}

function currentTime(): string {
  return new Intl.DateTimeFormat("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date());
}

function historyTextFor(approval: ApprovalData): string {
  const firstFile = approval.files[0]?.name ?? "a file";
  if (approval.title.startsWith("Edit file content")) {
    return `${approval.agent} edited ${firstFile}`;
  }
  if (approval.title.startsWith("Rename")) {
    return `${approval.agent} renamed and moved ${approval.files.length} files`;
  }
  if (approval.title.startsWith("Add tags")) {
    return `${approval.agent} added tags to ${approval.files.length} files`;
  }
  return `${approval.agent} applied ${approval.title}`;
}

/** Activity with pending approvals, local approve/reject flow and history (UI_SPEC.md 4.5). */
export function ActivityPage() {
  const { approvals, setApprovals } = useDemoWorkspace();
  const [history, setHistory] = useState<readonly HistoryEntry[]>(demoHistory);
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [toast, setToast] = useState<ToastState | null>(null);

  function decide(approvalId: string, decision: "approve" | "reject") {
    const approval = approvals.find((entry) => entry.id === approvalId);
    if (!approval) {
      return;
    }
    const previousApprovals = approvals;
    const previousHistory = history;
    const entry: HistoryEntry = {
      id: `history-${approval.id}`,
      time: currentTime(),
      initial: approval.initial,
      actor: "agents",
      text:
        decision === "approve"
          ? historyTextFor(approval)
          : `Rejected ${approval.agent}'s ${approval.title.toLowerCase()}`,
      subtitle:
        decision === "approve"
          ? "Approved by you · snapshot kept for 30 days"
          : "Rejected by you · nothing was written",
    };

    setApprovals(previousApprovals.filter((item) => item.id !== approvalId));
    setHistory([entry, ...previousHistory]);
    setToast({
      message:
        decision === "approve"
          ? `Approved — ${approval.agent}'s change applied`
          : `Rejected — ${approval.agent}'s change discarded`,
      tone: decision === "approve" ? "success" : "info",
      actionLabel: "Undo",
      onAction: () => {
        setApprovals(previousApprovals);
        setHistory(previousHistory);
        setToast(null);
      },
    });
  }

  function showUnavailable() {
    setToast({ message: "Available in a later version", tone: "info" });
  }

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
          onClick={showUnavailable}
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
          aria-label={`${approvals.length} pending approvals`}
          className="rounded-xs bg-surface-hover px-1.5 py-0.5 text-sm text-text-faint"
        >
          {approvals.length}
        </span>
      </div>

      {approvals.length === 0 ? (
        <div className="rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-8 text-center text-base text-text-placeholder">
          Nothing waiting for your approval.
        </div>
      ) : (
        <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          {approvals.map((approval) => (
            <ApprovalCard
              key={approval.id}
              approval={approval}
              onApprove={(id) => decide(id, "approve")}
              onReject={(id) => decide(id, "reject")}
            />
          ))}
        </div>
      )}

      <div className="mt-7">
        <HistoryList
          entries={history}
          filter={filter}
          onFilterChange={setFilter}
          onUndo={showUnavailable}
        />
      </div>

      {toast ? (
        <Toast
          message={toast.message}
          tone={toast.tone}
          actionLabel={toast.actionLabel}
          onAction={toast.onAction}
        />
      ) : null}
    </div>
  );
}
