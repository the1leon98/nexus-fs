import { showHidden } from "../lib/visibleText";
import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight, Undo2 } from "lucide-react";
import type {
  AgentProfileDto,
  ApprovalDto,
  OperationDetailDto,
  OperationSummaryDto,
} from "../generated/protocol";
import type { HistoryFilter } from "../components/HistoryList";
import { ApprovalCard } from "../components/ApprovalCard";
import { AuditView } from "../components/AuditView";
import { Avatar } from "../components/Avatar";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Toast } from "../components/Toast";
import { useApprovals } from "../data/useApprovals";
import { useOperations } from "../data/useOperations";
import { agentName, describeAgentError } from "../lib/agentText";
import { nexusCall } from "../lib/nexus";
import {
  describeOperationError,
  isUndoable,
  itemErrorText,
  operationKindLabel,
  operationOutcomeText,
  operationStatusLabel,
} from "../lib/operationText";
import { operationClockLabel, operationTouchesFolder } from "../lib/operations";
import { isEditableTarget, isPlainControl } from "../lib/shortcuts";

interface ToastState {
  readonly message: string;
  readonly tone: "success" | "info" | "error";
  readonly actionLabel?: string;
  readonly onAction?: () => void;
}

interface UndoConfirmState {
  readonly opId: string;
  readonly summary: string;
}

const filters: readonly { id: HistoryFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "you", label: "You" },
  { id: "agents", label: "Agents" },
];

function isUser(principal: string): boolean {
  return principal.startsWith("user:");
}

/** The name people read for a principal: "You" for the desktop, "You (CLI)" for the CLI, else the agent's id. */
function principalLabel(principal: string): string {
  if (principal === "user:cli") {
    return "You (CLI)";
  }
  return isUser(principal) ? "You" : principal.replace(/^agent:/, "");
}

function filterMatches(
  entry: OperationSummaryDto,
  filter: HistoryFilter,
): boolean {
  if (filter === "all") {
    return true;
  }
  return filter === "you" ? isUser(entry.principal) : !isUser(entry.principal);
}

/** "Today", "Yesterday" or a short date, used for the history groups. */
function dayLabel(createdAt: number, now = new Date()): string {
  const date = new Date(createdAt);
  const sameDay = (other: Date) =>
    date.getFullYear() === other.getFullYear() &&
    date.getMonth() === other.getMonth() &&
    date.getDate() === other.getDate();
  if (sameDay(now)) {
    return "Today";
  }
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (sameDay(yesterday)) {
    return "Yesterday";
  }
  return new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(date);
}

/**
 * Activity: the real operation history with details and undo (UI_SPEC.md 4.5, S5-10).
 *
 * Every entry comes from `ops.history`; `ops.get` fills the expanded details. Undo is offered only
 * where the core allows it, and an operation that created or copied a folder warns first that the
 * whole folder goes to the recycle bin.
 */
export function ActivityPage() {
  const operations = useOperations();
  const approvals = useApprovals();
  const [profiles, setProfiles] = useState<readonly AgentProfileDto[]>([]);
  const [decidingId, setDecidingId] = useState<string | null>(null);
  const [tab, setTab] = useState<"activity" | "audit">("activity");
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [toast, setToast] = useState<ToastState | null>(null);
  const [details, setDetails] = useState<
    Readonly<Record<string, OperationDetailDto>>
  >({});
  const [expanded, setExpanded] = useState<readonly string[]>([]);
  const [undoConfirm, setUndoConfirm] = useState<UndoConfirmState | null>(null);

  const history = operations.history;
  const visible = history.filter((entry) => filterMatches(entry, filter));

  useEffect(() => {
    let active = true;
    void nexusCall({ method: "profiles.list", params: {} })
      .then((result) => {
        if (active) {
          setProfiles(result.profiles);
        }
      })
      .catch(() => {
        // The card falls back to the profile slug from the principal when no name is available.
      });
    return () => {
      active = false;
    };
  }, []);

  async function decideApproval(
    approval: ApprovalDto,
    decision: "approve" | "reject",
  ) {
    setDecidingId(approval.approval_id);
    const name = agentName(approval.requested_by, profiles);
    try {
      const result = await approvals.decide(approval.approval_id, decision);
      if (decision === "approve" && result.operation.status !== "succeeded") {
        // The decision is recorded, but the core did not run the change (e.g. CONFLICT after an
        // external edit): report the reason and offer no Undo for an operation that never ran.
        setToast({
          message: `Approved, but ${name}'s change was not applied. ${
            operationOutcomeText(
              result.operation.status,
              result.operation.error_code,
            ) ?? "Open the history for details."
          }`,
          tone: "error",
        });
      } else if (decision === "approve") {
        setToast({
          message: `Approved — ${name}'s change applied`,
          tone: "success",
          actionLabel: "Undo",
          onAction: () => void undoApproved(result.operation.op_id),
        });
      } else {
        setToast({ message: `Rejected ${name}'s change.`, tone: "info" });
      }
    } catch (reason) {
      setToast({ message: describeAgentError(reason), tone: "error" });
    } finally {
      setDecidingId(null);
    }
  }

  async function undoApproved(opId: string) {
    try {
      await operations.undo(opId);
      setToast({
        message: "The approved change was undone.",
        tone: "success",
      });
    } catch (reason) {
      setToast({ message: describeOperationError(reason), tone: "error" });
    }
  }

  async function toggleDetails(opId: string) {
    if (expanded.includes(opId)) {
      setExpanded((current) => current.filter((id) => id !== opId));
      return;
    }
    setExpanded((current) => [...current, opId]);
    if (details[opId] !== undefined) {
      return;
    }
    try {
      const result = await nexusCall({
        method: "ops.get",
        params: { op_id: opId },
      });
      setDetails((current) => ({ ...current, [opId]: result.operation }));
    } catch (reason) {
      setToast({ message: describeOperationError(reason), tone: "info" });
    }
  }

  async function performUndo(opId: string) {
    setUndoConfirm(null);
    try {
      await operations.undo(opId);
      setToast({ message: "The operation was undone.", tone: "success" });
    } catch (reason) {
      setToast({ message: describeOperationError(reason), tone: "info" });
    }
  }

  async function requestUndo(opId: string, summary: string) {
    try {
      const result = await nexusCall({
        method: "ops.get",
        params: { op_id: opId },
      });
      if (await operationTouchesFolder(result.operation)) {
        setUndoConfirm({ opId, summary });
        return;
      }
      await performUndo(opId);
    } catch (reason) {
      setToast({ message: describeOperationError(reason), tone: "info" });
    }
  }

  function undoLast() {
    const last = operations.lastSessionOperation;
    if (last === null) {
      setToast({ message: "Nothing to undo from this session.", tone: "info" });
      return;
    }
    void requestUndo(last.op_id, last.summary);
  }

  // Ctrl+Z also works on the Activity page; a text field keeps its own undo.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isEditableTarget(event.target) || undoConfirm !== null) {
        return;
      }
      if (
        isPlainControl(event) &&
        !event.shiftKey &&
        event.key.toLowerCase() === "z"
      ) {
        event.preventDefault();
        undoLast();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  const groups: { label: string; entries: OperationSummaryDto[] }[] = [];
  for (const entry of visible) {
    const label = dayLabel(entry.created_at);
    const last = groups[groups.length - 1];
    if (last !== undefined && last.label === label) {
      last.entries.push(entry);
    } else {
      groups.push({ label, entries: [entry] });
    }
  }

  return (
    <div className="h-full min-w-0 flex-1 overflow-y-auto px-7 pb-8 pt-6">
      <div className="flex items-end gap-3">
        <div className="min-w-0 flex-1">
          <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
            Activity
          </h1>
          <p className="m-0 mt-1 text-base text-text-subtle">
            Every change by you and your agents. Each one can be undone.
          </p>
        </div>
        <div
          role="tablist"
          aria-label="Activity views"
          className="flex flex-none items-center gap-0.5 rounded-lg border border-border-default bg-surface-input p-[3px]"
        >
          <button
            type="button"
            role="tab"
            aria-selected={tab === "activity"}
            onClick={() => setTab("activity")}
            className={`h-7 rounded-md px-3 text-base ${
              tab === "activity"
                ? "bg-surface-hover-strong text-text-primary"
                : "text-text-faint hover:text-text-secondary"
            }`}
          >
            Activity
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "audit"}
            onClick={() => setTab("audit")}
            className={`h-7 rounded-md px-3 text-base ${
              tab === "audit"
                ? "bg-surface-hover-strong text-text-primary"
                : "text-text-faint hover:text-text-secondary"
            }`}
          >
            Audit
          </button>
        </div>
        <button
          type="button"
          onClick={undoLast}
          className="flex h-[34px] flex-none items-center gap-2 rounded-lg border border-border-strong bg-surface-input px-3 text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <Undo2 size={15} strokeWidth={1.75} aria-hidden="true" />
          Undo last
          <kbd className="font-sans text-sm font-normal text-text-placeholder">
            Ctrl Z
          </kbd>
        </button>
      </div>

      {tab === "audit" ? <AuditView profiles={profiles} /> : null}

      {tab === "activity" ? (
        <>
          <div className="mb-3 mt-[22px] flex items-center gap-2.5">
            <h2 className="m-0 text-lg font-semibold text-text-primary">
              Waiting for your approval
            </h2>
            <span
              aria-label={`${approvals.pendingCount} pending approvals`}
              className="flex h-5 min-w-5 items-center justify-center rounded-[6px] bg-surface-hover-strong px-1.5 text-sm font-semibold text-text-secondary"
            >
              {approvals.pendingCount}
            </span>
          </div>

          {approvals.error !== null ? (
            <p
              role="alert"
              className="m-0 mb-3 rounded-lg border border-border-default bg-surface-card px-3 py-2 text-sm text-text-subtle"
            >
              {approvals.error}
            </p>
          ) : null}

          {approvals.loading && approvals.approvals.length === 0 ? (
            <div className="rounded-xl border border-border-default bg-surface-panel px-4 py-6 text-center text-base text-text-placeholder">
              Loading approvals…
            </div>
          ) : approvals.approvals.length === 0 ? (
            <div className="rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-8 text-center text-base text-text-placeholder">
              Nothing waiting for your approval. Changes that agents want to
              make appear here before anything is written.
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
              {approvals.approvals.map((approval) => (
                <ApprovalCard
                  key={approval.approval_id}
                  approval={approval}
                  agentName={agentName(approval.requested_by, profiles)}
                  busy={decidingId === approval.approval_id}
                  onApprove={(entry) => void decideApproval(entry, "approve")}
                  onReject={(entry) => void decideApproval(entry, "reject")}
                />
              ))}
            </div>
          )}

          <section aria-label="History" className="mt-[30px] flex flex-col gap-3">
            <div className="flex items-center">
              <h2 className="m-0 flex-1 text-lg font-semibold">History</h2>
              <div
                role="group"
                aria-label="Filter history"
                className="flex items-center gap-0.5 rounded-lg border border-border-default bg-surface-input p-[3px]"
              >
                {filters.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    aria-pressed={filter === item.id}
                    onClick={() => setFilter(item.id)}
                    className={`h-[26px] rounded-sm px-3 text-md ${
                      filter === item.id
                        ? "bg-surface-hover-strong text-text-primary"
                        : "text-text-faint hover:text-text-secondary"
                    }`}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            </div>

            {operations.error !== null ? (
              <p className="m-0 rounded-lg border border-border-default bg-surface-card px-3 py-2 text-sm text-text-subtle">
                {operations.error}
              </p>
            ) : null}

            {operations.loading && history.length === 0 ? (
              <div className="rounded-xl border border-border-default bg-surface-panel px-4 py-6 text-center text-base text-text-placeholder">
                Loading history…
              </div>
            ) : groups.length === 0 ? (
              <div className="rounded-xl border border-border-default bg-surface-panel px-4 py-6 text-center text-base text-text-placeholder">
                No history entries yet. File actions you make in NEXUS appear
                here.
              </div>
            ) : (
              groups.map((group) => (
                <div
                  key={group.label}
                  className="overflow-hidden rounded-xl border border-border-default bg-surface-panel"
                >
                  <div className="flex h-[34px] items-center border-b border-border-default bg-surface-header px-4 text-md font-medium text-text-faint">
                    {group.label}
                  </div>
                  {group.entries.map((entry) => {
                    const open = expanded.includes(entry.op_id);
                    const detail = details[entry.op_id];
                    const outcome = operationOutcomeText(
                      entry.status,
                      entry.error_code,
                    );
                    return (
                      <div
                        key={entry.op_id}
                        data-op-id={entry.op_id}
                        className="flex min-h-14 flex-col justify-center border-b border-border-subtle py-2 pl-4 pr-3 last:border-b-0"
                      >
                        <div className="flex items-center gap-3">
                          <span className="w-[52px] flex-none text-md tabular-nums text-text-faint">
                            {operationClockLabel(entry.created_at)}
                          </span>
                          <Avatar
                            initial={
                              isUser(entry.principal)
                                ? "L"
                                : agentName(entry.principal, profiles).charAt(0).toUpperCase()
                            }
                            label={
                              isUser(entry.principal) ? "You" : agentName(entry.principal, profiles)
                            }
                            className="!h-[30px] !w-[30px]"
                          />
                          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                            <span className="truncate text-body text-text-primary">
                              {showHidden(entry.summary)}
                            </span>
                            <span className="truncate text-sm text-text-faint">
                              {`${operationStatusLabel(entry.status)} · ${operationKindLabel(entry.kind)} · ${principalLabel(entry.principal)}`}
                            </span>
                            {outcome === null ? null : (
                              <span className="text-sm text-text-secondary">
                                {outcome}
                              </span>
                            )}
                            {entry.kind === "delete" ? (
                              <span className="text-sm text-text-faint">
                                Restore deleted files in the Windows recycle
                                bin.
                              </span>
                            ) : null}
                          </div>
                          <button
                            type="button"
                            aria-expanded={open}
                            onClick={() => void toggleDetails(entry.op_id)}
                            className="flex h-7 flex-none items-center gap-1 rounded-md px-2 text-sm text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
                          >
                            {open ? (
                              <ChevronDown
                                size={12}
                                strokeWidth={2}
                                aria-hidden="true"
                              />
                            ) : (
                              <ChevronRight
                                size={12}
                                strokeWidth={2}
                                aria-hidden="true"
                              />
                            )}
                            Details
                          </button>
                          {isUndoable(entry) && isUser(entry.principal) ? (
                            <button
                              type="button"
                              aria-label={`Undo ${entry.summary}`}
                              onClick={() =>
                                void requestUndo(entry.op_id, entry.summary)
                              }
                              className="flex h-7 flex-none items-center gap-1.5 rounded-md border border-border-strong bg-surface-input px-2 text-sm text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
                            >
                              <Undo2
                                size={12}
                                strokeWidth={2}
                                aria-hidden="true"
                              />
                              Undo
                            </button>
                          ) : null}
                        </div>

                        {open ? (
                          <div className="ml-[106px] mt-2 flex flex-col gap-1 rounded-lg border border-border-subtle bg-surface-card px-3 py-2">
                            {detail === undefined ? (
                              <span className="text-sm text-text-placeholder">
                                Loading details…
                              </span>
                            ) : detail.items.length === 0 ? (
                              <span className="text-sm text-text-placeholder">
                                This operation has no stored steps.
                              </span>
                            ) : (
                              detail.items.map((item) => {
                                const problem = itemErrorText(item.error_code);
                                return (
                                  <div
                                    key={item.seq}
                                    className="flex flex-col gap-0.5 border-b border-border-subtle pb-1 last:border-b-0 last:pb-0"
                                  >
                                    <span className="text-sm text-text-secondary">
                                      {`${item.seq + 1}. ${item.action} · ${item.status}`}
                                    </span>
                                    <span
                                      className="truncate text-sm text-text-faint"
                                      title={
                                        item.dst_path ?? item.src_path ?? ""
                                      }
                                    >
                                      {item.src_path !== null &&
                                      item.src_path !== undefined
                                        ? `${item.src_path}${item.dst_path ? ` → ${item.dst_path}` : ""}`
                                        : (item.dst_path ?? "—")}
                                    </span>
                                    {problem === null ? null : (
                                      <span className="text-sm text-text-secondary">
                                        {problem}
                                      </span>
                                    )}
                                  </div>
                                );
                              })
                            )}
                          </div>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              ))
            )}
          </section>
        </>
      ) : null}

      {undoConfirm !== null ? (
        <ConfirmDialog
          title="Undo this operation?"
          message={`Undo “${undoConfirm.summary}”?`}
          detail="This operation created or copied a folder. Undoing it moves the whole folder and everything inside it to the Windows recycle bin."
          confirmLabel="Undo"
          tone="danger"
          onConfirm={() => void performUndo(undoConfirm.opId)}
          onCancel={() => setUndoConfirm(null)}
        />
      ) : null}

      {toast ? (
        <Toast
          message={toast.message}
          tone={toast.tone}
          actionLabel={toast.actionLabel}
          onAction={toast.onAction}
          onClose={() => setToast(null)}
        />
      ) : null}
    </div>
  );
}
