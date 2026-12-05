import { Bot, Check, Undo2, X } from "lucide-react";
import type { ApprovalData } from "../demo/demoData";
import { Avatar } from "./Avatar";
import { FileIcon } from "./FileIcon";

interface ApprovalCardProps {
  readonly approval: ApprovalData;
  readonly onApprove: (id: string) => void;
  readonly onReject: (id: string) => void;
}

/** One pending agent proposal with a diff preview (UI_SPEC.md 4.5). */
export function ApprovalCard({ approval, onApprove, onReject }: ApprovalCardProps) {
  return (
    <article className="flex flex-col gap-3 rounded-xl border border-border-default bg-surface-card p-4">
      <header className="flex items-start gap-2.5">
        <Avatar initial={approval.initial} label={approval.agent} />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex items-center gap-2">
            <span className="text-base font-semibold text-text-primary">{approval.agent}</span>
            <span className="flex h-5 items-center gap-1 rounded-xs border border-border-strong px-1.5 text-xs text-text-muted">
              <Bot size={11} strokeWidth={2} aria-hidden="true" />
              Agent
            </span>
          </div>
          <span className="truncate text-sm text-text-faint">
            {`${approval.provider} · ${approval.model} · ${approval.time}`}
          </span>
        </div>
      </header>

      <div className="flex flex-col gap-1">
        <h3 className="m-0 text-base font-semibold text-text-primary">{approval.title}</h3>
        <p className="m-0 text-base text-text-subtle">{approval.description}</p>
      </div>

      <div className="flex flex-wrap gap-1.5">
        {approval.files.map((file) => (
          <span
            key={file.name}
            className="inline-flex h-6 max-w-full items-center gap-1.5 rounded-md border border-border-default bg-surface-input px-1.5 text-sm text-text-secondary"
          >
            <FileIcon icon={file.icon} size={14} />
            <span className="truncate">{file.name}</span>
          </span>
        ))}
      </div>

      <div className="rounded-lg border border-border-default bg-surface-inset p-3">
        <div className="mb-2 flex items-center justify-between text-sm text-text-faint">
          <span>{approval.diffTitle}</span>
          <span>{approval.stats}</span>
        </div>
        <div className="flex flex-col gap-0.5 font-mono text-xs leading-5">
          {approval.lines.map((line, index) => (
            <div
              key={`${line.kind}-${index}`}
              className={`whitespace-pre-wrap break-all ${
                line.kind === "remove"
                  ? "text-text-danger"
                  : line.kind === "add"
                    ? "text-status-success"
                    : "text-text-muted"
              }`}
            >
              <span aria-hidden="true" className="mr-1 inline-block w-2 text-text-placeholder">
                {line.kind === "remove" ? "-" : line.kind === "add" ? "+" : " "}
              </span>
              {line.text}
            </div>
          ))}
        </div>
      </div>

      <footer className="flex items-center gap-2">
        <span className="flex items-center gap-1.5 text-sm text-text-faint">
          <Undo2 size={14} strokeWidth={1.75} aria-hidden="true" />
          Undoable
        </span>
        <span className="flex-1" />
        <button
          type="button"
          aria-label={`Reject ${approval.agent}'s change`}
          onClick={() => onReject(approval.id)}
          className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-2.5 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <X size={14} strokeWidth={2} aria-hidden="true" />
          Reject
        </button>
        <button
          type="button"
          aria-label={`Approve ${approval.agent}'s change`}
          onClick={() => onApprove(approval.id)}
          className="flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-2.5 text-base font-medium text-text-strong hover:brightness-110"
        >
          <Check size={14} strokeWidth={2.5} aria-hidden="true" />
          Approve
        </button>
      </footer>
    </article>
  );
}
