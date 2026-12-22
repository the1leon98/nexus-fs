import { showHidden } from "../lib/visibleText";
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
import { FileName } from "./FileName";

/**
 * One line of the change: removed text is grey and struck through, added text stands on a green tint.
 *
 * Long lines wrap instead of being cut off as in the design: a person must see everything that an
 * approval would write.
 */
function ChangeLine({ kind, text }: DiffLine) {
  return (
    <div className={`flex gap-2 px-2.5 ${kind === "add" ? "bg-surface-diff-add" : ""}`}>
      <span
        aria-hidden="true"
        className={`w-2.5 flex-none ${kind === "add" ? "text-text-diff-add" : "text-text-faint"}`}
      >
        {kind === "remove" ? "−" : kind === "add" ? "+" : " "}
      </span>
      <span
        className={`min-w-0 whitespace-pre-wrap break-all ${
          kind === "remove"
            ? "text-text-faint line-through"
            : kind === "add"
              ? "text-text-primary"
              : "text-text-muted"
        }`}
      >
        {showHidden(text)}
      </span>
    </div>
  );
}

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
    claim === null ? "Provider not reported" : showHidden(`${claim.provider} · ${claim.model}`);
  const locality =
    claim === null
      ? ""
      : claim.locality === "local"
        ? "Local"
        : claim.locality === "cloud"
          ? "Cloud"
          : showHidden(claim.locality);

  return (
    <article
      data-approval-id={approval.approval_id}
      className="flex min-w-0 flex-col rounded-xl border border-border-default bg-surface-card p-4"
    >
      <header className="flex items-center gap-2.5">
        <Avatar initial={initial} label={agentName} className="!h-9 !w-9 !text-lg !text-text-primary" />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex items-center gap-2">
            <span className="truncate text-body font-semibold text-text-primary">
              {agentName}
            </span>
            <span className="flex h-[18px] flex-none items-center gap-1 rounded-xs bg-surface-badge px-1.5 text-2xs text-text-muted">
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

      <div className="mt-3.5 flex flex-col gap-[3px]">
        <h3 className="m-0 text-body font-semibold text-text-primary">
          {approvalTitle(approval)}
        </h3>
        {reason !== null ? (
          <p
            className="m-0 whitespace-pre-wrap break-words text-md leading-[1.45] text-text-muted"
            title="Untrusted text supplied by the agent. It is shown as plain text."
          >
            {showHidden(reason.text)}
          </p>
        ) : null}
      </div>

      <div className="mt-3 flex flex-wrap gap-1.5">
        {preview.paths.map((path, index) => {
          const shown = baseName(path.source_path ?? path.path);
          const type = fileTypeInfo(shown);
          return (
            <span
              key={`${path.path}-${index}`}
              title={showHidden(path.path)}
              className="inline-flex h-6 max-w-full items-center gap-1.5 rounded-sm border border-border-chip bg-surface-menu-hover pl-1.5 pr-2 text-sm text-text-secondary"
            >
              <FileIcon icon={type.icon} size={16} />
              <span className="truncate">
                <FileName name={shown} kind={type.kind} />
              </span>
            </span>
          );
        })}
      </div>

      <div className="mt-3 rounded-lg border border-border-default bg-surface-code py-2">
        <div className="flex items-center justify-between gap-2 px-2.5 pb-1.5 text-xs text-text-placeholder">
          <span>Preview of change</span>
          <span className="flex-none">{approvalStats(approval)}</span>
        </div>
        {diff !== null ? (
          <div
            data-diff="true"
            className="max-h-64 overflow-y-auto font-mono text-sm leading-5"
          >
            {lines.map((line, index) => (
              <ChangeLine key={`${line.kind}-${index}`} kind={line.kind} text={line.text} />
            ))}
          </div>
        ) : (
          <div className="max-h-64 overflow-y-auto font-mono text-sm leading-5">
            {preview.paths.map((path, index) => (
              <div key={`${path.path}-${index}`}>
                {path.source_path !== undefined && path.source_path !== null ? (
                  <ChangeLine kind="remove" text={path.source_path} />
                ) : null}
                <ChangeLine kind="add" text={path.path} />
              </div>
            ))}
          </div>
        )}
        {diff !== null && diff.truncated ? (
          <p className="m-0 mt-2 px-2.5 text-sm text-text-faint">
            The diff is longer than {Math.round(diff.limit_bytes / 1024)} KiB and
            was shortened. Open the file after approval to see the rest.
          </p>
        ) : null}
      </div>

      <footer className="mt-auto flex items-center gap-2 pt-3.5">
        <span className="flex items-center gap-1.5 text-sm text-text-faint">
          <Undo2 size={13} strokeWidth={1.75} aria-hidden="true" />
          Undoable
        </span>
        <span className="flex-1" />
        <button
          type="button"
          disabled={busy}
          aria-label={`Reject ${agentName}'s change`}
          onClick={() => onReject(approval)}
          className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary disabled:opacity-60"
        >
          <X size={14} strokeWidth={2} aria-hidden="true" />
          Reject
        </button>
        <button
          type="button"
          disabled={busy}
          aria-label={`Approve ${agentName}'s change`}
          onClick={() => onApprove(approval)}
          className="flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-semibold text-text-strong hover:brightness-110 disabled:opacity-60"
        >
          <Check size={14} strokeWidth={2.5} aria-hidden="true" />
          Approve
        </button>
      </footer>
    </article>
  );
}
