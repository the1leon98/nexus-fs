import { useEffect } from "react";
import { CheckCircle2, Info } from "lucide-react";

interface ToastProps {
  readonly message: string;
  /** Optional action label, usually "Undo". */
  readonly actionLabel?: string;
  readonly onAction?: () => void;
  readonly tone?: "success" | "info";
}

/**
 * Bottom-centered toast (UI_SPEC.md 3.8). `Ctrl+Z` triggers the optional action, matching the
 * shortcut hint in the design.
 */
export function Toast({ message, actionLabel, onAction, tone = "success" }: ToastProps) {
  useEffect(() => {
    if (!onAction) {
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "z") {
        event.preventDefault();
        onAction();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onAction]);

  const Icon = tone === "success" ? CheckCircle2 : Info;

  return (
    <div
      role="status"
      aria-live="polite"
      className="fixed bottom-9 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-xl border border-border-default bg-surface-panel py-2.5 pl-3.5 pr-3 shadow-popover"
    >
      <Icon
        size={17}
        strokeWidth={2}
        aria-hidden="true"
        className={tone === "success" ? "text-status-success" : "text-status-info"}
      />
      <span className="whitespace-nowrap text-base text-text-primary">{message}</span>
      {actionLabel && onAction ? (
        <button
          type="button"
          onClick={onAction}
          className="ml-1 flex h-7 items-center gap-1.5 rounded-md border border-border-strong bg-surface-hover-strong px-2 text-base font-medium text-text-primary hover:bg-surface-hover"
        >
          {actionLabel}
          <kbd className="rounded-xs border border-border-strong bg-surface-panel px-1 text-xs leading-4 text-text-muted">
            Ctrl Z
          </kbd>
        </button>
      ) : null}
    </div>
  );
}
