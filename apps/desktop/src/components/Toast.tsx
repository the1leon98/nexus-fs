import { showHidden } from "../lib/visibleText";
import { useEffect, useRef, useState } from "react";
import { CheckCircle2, Info, TriangleAlert, X } from "lucide-react";

/** How long a toast stays without the mouse over it (S6-00). */
export const TOAST_DURATION_MS = {
  success: 4000,
  info: 8000,
  error: 8000,
} as const;

export type ToastTone = keyof typeof TOAST_DURATION_MS;

interface ToastProps {
  readonly message: string;
  /** Optional action label, usually "Undo". */
  readonly actionLabel?: string;
  readonly onAction?: () => void;
  readonly tone?: ToastTone;
  /** Called by the timer and by the close button. Without it the toast stays. */
  readonly onClose?: () => void;
}

const ICONS = {
  success: CheckCircle2,
  info: Info,
  error: TriangleAlert,
} as const;

const ICON_CLASSES = {
  success: "text-status-success",
  info: "text-status-info",
  error: "text-status-danger",
} as const;

/**
 * Bottom-centered toast (UI_SPEC.md 3.8).
 *
 * A success disappears after 4 s, an error after 8 s, and every toast has a close button. While the
 * mouse is over the toast the timer pauses, so a toast with "Undo" cannot vanish under the pointer
 * (S6-00). The timer runs on the page clock, which the tests freeze.
 */
export function Toast({
  message,
  actionLabel,
  onAction,
  tone = "success",
  onClose,
}: ToastProps) {
  const Icon = ICONS[tone];
  const [hovered, setHovered] = useState(false);
  /** Time the toast has left; a hover continues with the rest instead of starting again. */
  const remaining = useRef<number>(TOAST_DURATION_MS[tone]);

  useEffect(() => {
    remaining.current = TOAST_DURATION_MS[tone];
  }, [tone, message]);

  useEffect(() => {
    if (onClose === undefined || hovered) {
      return;
    }
    const started = Date.now();
    const timer = setTimeout(() => onClose(), remaining.current);
    return () => {
      clearTimeout(timer);
      remaining.current = Math.max(
        0,
        remaining.current - (Date.now() - started),
      );
    };
  }, [hovered, message, onClose]);

  return (
    <div
      role="status"
      aria-live="polite"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      className="fixed bottom-9 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-xl border border-border-default bg-surface-panel py-2.5 pl-3.5 pr-2 shadow-popover"
    >
      <Icon
        size={17}
        strokeWidth={2}
        aria-hidden="true"
        className={ICON_CLASSES[tone]}
      />
      <span className="whitespace-nowrap text-base text-text-primary">
        {showHidden(message)}
      </span>
      {actionLabel && onAction ? (
        <button
          type="button"
          onClick={onAction}
          className="ml-1 flex h-7 items-center rounded-md border border-border-strong bg-surface-hover-strong px-2 text-base font-medium text-text-primary hover:bg-surface-hover"
        >
          {actionLabel}
        </button>
      ) : null}
      {onClose === undefined ? null : (
        <button
          type="button"
          aria-label="Close notification"
          onClick={onClose}
          className="flex h-7 w-7 flex-none items-center justify-center rounded-md text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <X size={15} strokeWidth={2} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
