import { useEffect, useId, useRef } from "react";
import type { ReactNode } from "react";
import { X } from "lucide-react";

interface DialogProps {
  readonly title: string;
  readonly description?: string;
  readonly children: ReactNode;
  readonly footer: ReactNode;
  readonly onClose: () => void;
  /** Optional wider panel for dialogs with a list (conflict, move to folder). */
  readonly wide?: boolean;
}

/**
 * Modal frame for the file-action dialogs (UI_SPEC.md 3.8).
 *
 * The backdrop uses the window colour; the panel uses the panel and popover tokens of the design.
 * Escape and the close button cancel, like every other surface of the app.
 */
export function Dialog({
  title,
  description,
  children,
  footer,
  onClose,
  wide = false,
}: DialogProps) {
  const titleId = useId();
  const panel = useRef<HTMLDivElement | null>(null);

  // The latest close handler; the key listener below is registered once and must not be
  // re-registered on every render, or an Escape that re-renders the page can get lost.
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  useEffect(() => {
    // Keep the focus a child asked for (`autoFocus` on the name field or on Cancel); only an
    // empty dialog focuses its panel.
    if (!panel.current?.contains(document.activeElement)) {
      panel.current?.focus();
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closeRef.current();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <div
      className="fixed inset-0 z-[60] flex items-center justify-center bg-bg-window/80 p-6"
      onClick={onClose}
    >
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onClick={(event) => event.stopPropagation()}
        className={`flex max-h-full w-full flex-col overflow-hidden rounded-xl border border-border-strong bg-surface-panel shadow-popover ${
          wide ? "max-w-xl" : "max-w-md"
        }`}
      >
        <div className="flex items-start gap-3 border-b border-border-subtle px-4 py-3">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <h2
              id={titleId}
              className="m-0 text-lg font-semibold text-text-primary"
            >
              {title}
            </h2>
            {description === undefined ? null : (
              <p className="m-0 text-sm text-text-subtle">{description}</p>
            )}
          </div>
          <button
            type="button"
            aria-label="Close dialog"
            onClick={onClose}
            className="flex h-7 w-7 flex-none items-center justify-center rounded-md text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
          >
            <X size={15} strokeWidth={1.75} aria-hidden="true" />
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3 text-base text-text-secondary">
          {children}
        </div>
        <div className="flex items-center justify-end gap-2 border-t border-border-subtle px-4 py-3">
          {footer}
        </div>
      </div>
    </div>
  );
}

/** Neutral secondary button of a dialog. */
export const dialogSecondaryClass =
  "flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary";

/** Red primary button of a dialog (Approve, Delete, Move). */
export const dialogPrimaryClass =
  "flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-medium text-text-strong hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50";
