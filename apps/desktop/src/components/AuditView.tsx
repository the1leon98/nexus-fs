import { showHidden } from "../lib/visibleText";
import { useEffect, useMemo, useState } from "react";
import { Download } from "lucide-react";
import type {
  AgentProfileDto,
  AuditEventDto,
  AuditEventTypeDto,
  AuditExportParams,
  AuditExportResult,
  AuditListParams,
} from "../generated/protocol";
import {
  AUDIT_EVENT_TYPES,
  agentName,
  auditDetailText,
  auditEventLabel,
  describeAgentError,
} from "../lib/agentText";
import { describeError } from "../lib/errors";
import { nexusCall } from "../lib/nexus";
import { pickFolder } from "../lib/pickFolder";
import { formatModified } from "../lib/fileRows";
import { Avatar } from "./Avatar";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "./Dialog";

type ExportFilters = Omit<AuditExportParams, "target_dir" | "dry_run">;

interface ExportPreview {
  readonly targetDir: string;
  readonly filters: ExportFilters;
  readonly result: AuditExportResult;
}

type RangeFilter = "all" | "hour" | "today" | "week" | "month";

const RANGES: readonly { readonly id: RangeFilter; readonly label: string }[] = [
  { id: "all", label: "Any time" },
  { id: "hour", label: "Last hour" },
  { id: "today", label: "Today" },
  { id: "week", label: "Past 7 days" },
  { id: "month", label: "Past 30 days" },
];

function createdAfter(range: RangeFilter, now = Date.now()): number | undefined {
  switch (range) {
    case "all":
      return undefined;
    case "hour":
      return now - 60 * 60 * 1000;
    case "today": {
      const start = new Date(now);
      start.setHours(0, 0, 0, 0);
      return start.getTime();
    }
    case "week":
      return now - 7 * 24 * 60 * 60 * 1000;
    case "month":
      return now - 30 * 24 * 60 * 60 * 1000;
    default:
      return undefined;
  }
}

function principalInitial(principal: string): string {
  if (principal.startsWith("user:")) {
    return "L";
  }
  const name = principal.replace(/^agent:/, "");
  return (name.charAt(0) || "A").toUpperCase();
}

function principalDisplay(
  principal: string,
  profiles: readonly AgentProfileDto[],
): string {
  if (principal === "user:desktop") {
    return "You";
  }
  if (principal === "user:cli") {
    return "You (CLI)";
  }
  if (principal.startsWith("agent:")) {
    return agentName(principal, profiles);
  }
  return principal;
}

/** Audit tab of the Activity page with caller, event type and time filters (S6-08). */
export function AuditView({
  profiles,
}: {
  readonly profiles: readonly AgentProfileDto[];
}) {
  const [principalFilter, setPrincipalFilter] = useState("all");
  const [eventTypeFilter, setEventTypeFilter] = useState<"all" | AuditEventTypeDto>("all");
  const [rangeFilter, setRangeFilter] = useState<RangeFilter>("all");
  const [events, setEvents] = useState<readonly AuditEventDto[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [exportBusy, setExportBusy] = useState(false);
  const [exportPreview, setExportPreview] = useState<ExportPreview | null>(
    null,
  );
  const [exportMessage, setExportMessage] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

  function exportFilters(): ExportFilters {
    const after = createdAfter(rangeFilter);
    return {
      ...(principalFilter === "all" ? {} : { principal: principalFilter }),
      ...(eventTypeFilter === "all" ? {} : { event_type: eventTypeFilter }),
      ...(after === undefined ? {} : { created_after: after }),
    };
  }

  async function prepareExport() {
    setExportBusy(true);
    setExportMessage(null);
    setExportError(null);
    try {
      const folder = await pickFolder();
      if (folder === null) {
        return;
      }
      const filters = exportFilters();
      const result = await nexusCall({
        method: "audit.export",
        params: { target_dir: folder, ...filters, dry_run: true },
      });
      setExportPreview({ targetDir: folder, filters, result });
    } catch (reason) {
      setExportError(describeError(reason));
    } finally {
      setExportBusy(false);
    }
  }

  async function saveExport() {
    if (exportPreview === null) {
      return;
    }
    setExportBusy(true);
    setExportError(null);
    try {
      const result = await nexusCall({
        method: "audit.export",
        params: {
          target_dir: exportPreview.targetDir,
          ...exportPreview.filters,
          dry_run: false,
        },
      });
      setExportPreview(null);
      setExportMessage(
        `Saved ${result.event_count} audit ${result.event_count === 1 ? "event" : "events"} to ${result.directory}\\${result.file_name}.`,
      );
    } catch (reason) {
      setExportPreview(null);
      setExportError(describeError(reason));
    } finally {
      setExportBusy(false);
    }
  }

  const callers = useMemo(() => {
    const entries: { value: string; label: string }[] = [
      { value: "user:desktop", label: "You (desktop)" },
      { value: "user:cli", label: "You (CLI)" },
    ];
    for (const profile of profiles) {
      entries.push({
        value: `agent:${profile.profile_id}`,
        label: `${profile.display_name} (agent)`,
      });
    }
    return entries;
  }, [profiles]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    const after = createdAfter(rangeFilter);
    const params: AuditListParams = {
      ...(principalFilter === "all" ? {} : { principal: principalFilter }),
      ...(eventTypeFilter === "all" ? {} : { event_type: eventTypeFilter }),
      ...(after === undefined ? {} : { created_after: after }),
    };
    void nexusCall({ method: "audit.list", params })
      .then((result) => {
        if (!active) {
          return;
        }
        setEvents(result.events);
        setNextCursor(result.next_cursor ?? null);
        setError(null);
      })
      .catch((reason: unknown) => {
        if (active) {
          setError(describeAgentError(reason));
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [eventTypeFilter, principalFilter, rangeFilter]);

  async function loadMore() {
    if (nextCursor === null) {
      return;
    }
    setLoadingMore(true);
    const after = createdAfter(rangeFilter);
    try {
      const result = await nexusCall({
        method: "audit.list",
        params: {
          ...(principalFilter === "all" ? {} : { principal: principalFilter }),
          ...(eventTypeFilter === "all" ? {} : { event_type: eventTypeFilter }),
          ...(after === undefined ? {} : { created_after: after }),
          cursor: nextCursor,
        },
      });
      setEvents((current) => [...current, ...result.events]);
      setNextCursor(result.next_cursor ?? null);
      setError(null);
    } catch (reason) {
      setError(describeAgentError(reason));
    } finally {
      setLoadingMore(false);
    }
  }

  return (
    <section aria-label="Audit" className="mt-6 flex flex-col gap-3">
      <div className="flex flex-wrap items-end gap-3">
        <label className="flex flex-col gap-1 text-sm text-text-faint">
          Caller
          <select
            aria-label="Filter by caller"
            value={principalFilter}
            onChange={(event) => setPrincipalFilter(event.target.value)}
            className="h-8 rounded-lg border border-border-strong bg-surface-input px-2 text-base text-text-secondary outline-none focus-visible:border-focus-ring"
          >
            <option value="all">All callers</option>
            {callers.map((entry) => (
              <option key={entry.value} value={entry.value}>
                {entry.label}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-sm text-text-faint">
          Event type
          <select
            aria-label="Event type"
            value={eventTypeFilter}
            onChange={(event) =>
              setEventTypeFilter(event.target.value as "all" | AuditEventTypeDto)
            }
            className="h-8 rounded-lg border border-border-strong bg-surface-input px-2 text-base text-text-secondary outline-none focus-visible:border-focus-ring"
          >
            <option value="all">All event types</option>
            {AUDIT_EVENT_TYPES.map((entry) => (
              <option key={entry.id} value={entry.id}>
                {entry.label}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-sm text-text-faint">
          Time
          <select
            aria-label="Time range"
            value={rangeFilter}
            onChange={(event) => setRangeFilter(event.target.value as RangeFilter)}
            className="h-8 rounded-lg border border-border-strong bg-surface-input px-2 text-base text-text-secondary outline-none focus-visible:border-focus-ring"
          >
            {RANGES.map((entry) => (
              <option key={entry.id} value={entry.id}>
                {entry.label}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          disabled={exportBusy || loading}
          onClick={() => void prepareExport()}
          className="ml-auto flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary disabled:opacity-60"
        >
          <Download size={14} strokeWidth={1.75} aria-hidden="true" />
          Export JSONL
        </button>
      </div>

      {exportMessage !== null ? (
        <p role="status" className="m-0 text-sm text-text-subtle">
          {exportMessage}
        </p>
      ) : null}
      {exportError !== null ? (
        <p
          role="alert"
          className="m-0 rounded-lg border border-border-default bg-surface-card px-3 py-2 text-sm text-text-subtle"
        >
          {exportError}
        </p>
      ) : null}
      {error !== null ? (
        <p
          role="alert"
          className="m-0 rounded-lg border border-border-default bg-surface-card px-3 py-2 text-sm text-text-subtle"
        >
          {error}
        </p>
      ) : null}

      <div className="overflow-hidden rounded-xl border border-border-default bg-surface-panel">
        <div className="grid grid-cols-[150px_minmax(0,170px)_150px_minmax(0,1fr)] gap-3 border-b border-border-subtle px-4 py-2 text-sm text-text-faint">
          <span>Time</span>
          <span>Caller</span>
          <span>Event</span>
          <span>Details</span>
        </div>
        {loading && events.length === 0 ? (
          <div className="px-4 py-6 text-center text-base text-text-placeholder">
            Loading audit log…
          </div>
        ) : events.length === 0 ? (
          <div className="px-4 py-6 text-center text-base text-text-placeholder">
            No audit events match these filters.
          </div>
        ) : (
          events.map((event) => {
            const detail = auditDetailText(event.details);
            const principal = principalDisplay(event.principal, profiles);
            return (
              <div
                key={event.event_id}
                data-audit-id={event.event_id}
                className="grid grid-cols-[150px_minmax(0,170px)_150px_minmax(0,1fr)] items-center gap-3 border-b border-border-subtle px-4 py-2.5 last:border-b-0"
              >
                <span className="truncate text-sm text-text-faint">
                  {formatModified(event.ts)}
                </span>
                <span className="flex min-w-0 items-center gap-2">
                  <Avatar
                    initial={principalInitial(event.principal)}
                    label={principal}
                  />
                  <span className="truncate text-base text-text-primary">
                    {principal}
                  </span>
                </span>
                <span className="truncate text-sm text-text-secondary">
                  {auditEventLabel(event.event_type)}
                </span>
                <span
                  className="flex min-w-0 flex-col gap-0.5"
                  title={showHidden(event.target ?? "")}
                >
                  <span className="truncate text-base text-text-primary">
                    {showHidden(event.target ?? "—")}
                  </span>
                  {detail.length > 0 ? (
                    <span className="truncate text-sm text-text-faint">
                      {detail}
                    </span>
                  ) : null}
                </span>
              </div>
            );
          })
        )}
      </div>

      {nextCursor !== null ? (
        <button
          type="button"
          disabled={loadingMore}
          onClick={() => void loadMore()}
          className="h-8 self-center rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong disabled:opacity-60"
        >
          {loadingMore ? "Loading…" : "Load more"}
        </button>
      ) : null}

      {exportPreview !== null ? (
        <Dialog
          title="Save audit export"
          description="Review the files before saving. NEXUS sends nothing."
          onClose={() => setExportPreview(null)}
          footer={
            <>
              <button
                type="button"
                disabled={exportBusy}
                onClick={() => setExportPreview(null)}
                className={dialogSecondaryClass}
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={exportBusy}
                onClick={() => void saveExport()}
                className={dialogPrimaryClass}
              >
                Save export
              </button>
            </>
          }
        >
          <p className="m-0 text-base text-text-secondary">
            {exportPreview.result.event_count} matching audit{" "}
            {exportPreview.result.event_count === 1 ? "event" : "events"} in{" "}
            <span className="break-all text-text-primary">
              {exportPreview.result.directory}
            </span>
            .
          </p>
          <p className="mb-1 mt-3 text-sm text-text-faint">Files to save</p>
          <ul
            aria-label="Files to save"
            className="m-0 flex list-none flex-col gap-1 rounded-lg border border-border-default bg-surface-card p-3"
          >
            <li className="break-all font-mono text-sm text-text-primary">
              {exportPreview.result.file_name}
            </li>
          </ul>
          <p className="mb-0 mt-3 text-sm text-text-faint">
            One JSON object per event with the same fields as the audit view and
            no file contents, chat text or keys. Existing files are never
            overwritten.
          </p>
        </Dialog>
      ) : null}
    </section>
  );
}
