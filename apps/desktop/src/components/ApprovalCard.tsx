import { Bot, Check, Undo2, X } from "lucide-react";
import type { ApprovalDto, ApprovalRiskDto } from "../generated/protocol";
import {
  approvalStats,
  approvalTitle,
  relativeTime,
} from "../lib/agentText";
import { fileTypeInfo } from "../lib/fileRows";
import { Avatar } from "./Avatar";
import { FileIcon } from "./FileIcon";

interface ApprovalCardProps {
  readonly approval: ApprovalDto;
  /** Display name of the requesting agent profile. */
  readonly agentName: string;
  readonly busy?: boolean;
  readonly onApprove: (approval: ApprovalDto) => void;
  readonly onReject: (approval: ApprovalDto) => void;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function riskLabel(risk: ApprovalRiskDto): string {
  switch (risk) {
    case "high":
      return "High risk";
    case "medium":
      return "Medium risk";
    case "low":
      return "Low risk";
    default:
      return "Risk";
  }
}

function expiryLabel(expiresAt: number, now = Date.now()): string {
  const remaining = expiresAt - now;
  if (remaining <= 0) {
    return "Expired";
  }
  const minutes = Math.ceil(remaining / 60_000);
  if (minutes < 60) {
    return `Expires in ${minutes} min`;
  }
  const hours = Math.ceil(minutes / 60);
  return `Expires in ${hours} h`;
}

interface DiffLine {
  readonly kind: "context" | "remove" | "add";
  readonly text: string;
}

function parseDiffLines(text: string): DiffLine[] {
  const lines: DiffLine[] = [];
  for (const raw of text.split(/\r?\n/)) {
    if (raw.length === 0) {
      continue;
    }
    if (raw.startsWith("--- ") || raw.startsWith("+++ ") || raw.startsWith("@@")) {
      if (raw.startsWith("@@")) {
        lines.push({ kind: "context", text: raw });
      }
      continue;
    }
    if (raw.startsWith("-")) {
      lines.push({ kind: "remove", text: raw.slice(1) });
    } else if (raw.startsWith("+")) {
      lines.push({ kind: "add", text: raw.slice(1) });
    } else {
      lines.push({ kind: "context", text: raw.startsWith(" ") ? raw.slice(1) : raw });
    }
  }
  return lines;
}

/**
 * One pending agent proposal with a diff preview (UI_SPEC.md 4.5, S6-07).
 *
 * Everything in the preview is foreign data and is rendered as plain text only. The provider and
 * model come from `client.display` and are labelled as claimed by the client.
 */
export function ApprovalCard({
  approval,
  agentName,
  busy = false,
  onApprove,
  onReject,
}: ApprovalCardProps) {
  const preview = approval.preview;
  const claim = preview.claimed_display ?? null;
  const reason = preview.reason ?? null;
  const diff = preview.diff ?? null;
  const lines = diff === null ? [] : parseDiffLines(diff.text);
  const initial = (agentName.trim().charAt(0) || "A").toUpperCase();
  const providerModel =
    claim === null ? "Provider not reported" : `${claim.provider} · ${claim.model}`;
  const locality =
    claim === null
      ? ""
      : claim.locality === "local"
        ? "Local"
        : claim.locality === "cloud"
          ? "Cloud"
          : claim.locality;

  return (
    <article
      data-approval-id={approval.approval_id}
      className="flex min-w-0 flex-col gap-3 rounded-xl border border-border-default bg-surface-card p-4"
    >
      <header className="flex items-start gap-2.5">
        <Avatar initial={initial} label={agentName} />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex items-center gap-2">
            <span className="truncate text-base font-semibold text-text-primary">
              {agentName}
            </span>
            <span className="flex h-5 flex-none items-center gap-1 rounded-xs border border-border-strong px-1.5 text-xs text-text-muted">
              <Bot size={11} strokeWidth={2} aria-hidden="true" />
              Agent
            </span>
          </div>
          <span
            className="truncate text-sm text-text-faint"
            title={`${providerModel} — claimed by the client; never used for authorization`}
          >
            {locality.length > 0 ? `${locality} · ` : ""}
            {providerModel} · {relativeTime(approval.created_at)}
          </span>
          <span className="truncate text-xs text-text-placeholder">
            claimed by the client · {riskLabel(approval.risk)} ·{" "}
            {expiryLabel(approval.expires_at)}
          </span>
        </div>
      </header>

      <div className="flex flex-col gap-1">
        <h3 className="m-0 text-base font-semibold text-text-primary">
          {approvalTitle(approval)}
        </h3>
        {reason !== null ? (
          <p
            className="m-0 whitespace-pre-wrap break-words text-base text-text-subtle"
            title="Untrusted text supplied by the agent. It is shown as plain text."
          >
            {reason.text}
          </p>
        ) : null}
      </div>

      <div className="flex flex-wrap gap-1.5">
        {preview.paths.map((path, index) => {
          const shown = baseName(path.source_path ?? path.path);
          const type = fileTypeInfo(shown);
          return (
            <span
              key={`${path.path}-${index}`}
              title={path.path}
              className="inline-flex h-6 max-w-full items-center gap-1.5 rounded-md border border-border-default bg-surface-input px-1.5 text-sm text-text-secondary"
            >
              <FileIcon icon={type.icon} size={14} />
              <span className="truncate">{shown}</span>
            </span>
          );
        })}
      </div>

      <div className="rounded-lg border border-border-default bg-surface-inset p-3">
        <div className="mb-2 flex items-center justify-between gap-2 text-sm text-text-faint">
          <span>Preview of change</span>
          <span className="flex-none">{approvalStats(approval)}</span>
        </div>
        {diff !== null ? (
          <div
            data-diff="true"
            className="flex max-h-64 flex-col gap-0.5 overflow-y-auto font-mono text-xs leading-5"
          >
            {lines.map((line, index) => (
              <div
                key={`${line.kind}-${index}`}
                className={`whitespace-pre-wrap break-all ${
                  line.kind === "remove"
                    ? "bg-surface-card px-1 text-text-danger"
                    : line.kind === "add"
                      ? "bg-surface-card px-1 text-status-success"
                      : "px-1 text-text-muted"
                }`}
              >
                <span
                  aria-hidden="true"
                  className="mr-1 inline-block w-2 text-text-placeholder"
                >
                  {line.kind === "remove" ? "-" : line.kind === "add" ? "+" : " "}
                </span>
                {line.text}
              </div>
            ))}
          </div>
        ) : (
          <div className="flex flex-col gap-0.5 font-mono text-xs leading-5">
            {preview.paths.map((path, index) => (
              <div key={`${path.path}-${index}`} className="break-all px-1">
                {path.source_path !== undefined && path.source_path !== null ? (
                  <>
                    <div className="text-text-danger">- {path.source_path}</div>
                    <div className="text-status-success">+ {path.path}</div>
                  </>
                ) : (
                  <div className="text-status-success">+ {path.path}</div>
                )}
              </div>
            ))}
          </div>
        )}
        {diff !== null && diff.truncated ? (
          <p className="m-0 mt-2 text-sm text-text-faint">
            The diff is longer than {Math.round(diff.limit_bytes / 1024)} KiB and
            was shortened. Open the file after approval to see the rest.
          </p>
        ) : null}
      </div>

      <footer className="mt-auto flex items-center gap-2">
        <span className="flex items-center gap-1.5 text-sm text-text-faint">
          <Undo2 size={14} strokeWidth={1.75} aria-hidden="true" />
          Undoable
        </span>
        <span className="flex-1" />
        <button
          type="button"
          disabled={busy}
          aria-label={`Reject ${agentName}'s change`}
          onClick={() => onReject(approval)}
          className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-2.5 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary disabled:opacity-60"
        >
          <X size={14} strokeWidth={2} aria-hidden="true" />
          Reject
        </button>
        <button
          type="button"
          disabled={busy}
          aria-label={`Approve ${agentName}'s change`}
          onClick={() => onApprove(approval)}
          className="flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-2.5 text-base font-medium text-text-strong hover:brightness-110 disabled:opacity-60"
        >
          <Check size={14} strokeWidth={2.5} aria-hidden="true" />
          Approve
        </button>
      </footer>
    </article>
  );
}
