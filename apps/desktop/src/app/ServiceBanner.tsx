import { RefreshCw, TriangleAlert } from "lucide-react";
import { SERVICE_UNREACHABLE_MESSAGE } from "../lib/serviceConnection";

/** Banner shown when the desktop host cannot reach the NEXUS service (S6-03). */
export function ServiceBanner({ onRetry }: { readonly onRetry: () => void }) {
  return (
    <div
      role="alert"
      className="flex flex-none items-center justify-center gap-3 border-t border-accent-tint-border bg-accent-tint px-4 py-2 text-base text-text-primary"
    >
      <TriangleAlert size={15} strokeWidth={2} aria-hidden="true" className="text-status-danger" />
      <span>{SERVICE_UNREACHABLE_MESSAGE}</span>
      <button
        type="button"
        onClick={onRetry}
        className="flex h-7 items-center gap-1.5 rounded-md border border-border-strong bg-surface-input px-2.5 text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
      >
        <RefreshCw size={13} strokeWidth={2} aria-hidden="true" />
        Retry
      </button>
    </div>
  );
}
