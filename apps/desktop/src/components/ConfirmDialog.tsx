import { showHidden } from "../lib/visibleText";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "./Dialog";

interface ConfirmDialogProps {
  readonly title: string;
  readonly message: string;
  /** Extra note below the message, for example the folder warning before an undo. */
  readonly detail?: string;
  readonly confirmLabel: string;
  readonly cancelLabel?: string;
  readonly tone?: "danger" | "default";
  readonly onConfirm: () => void;
  readonly onCancel: () => void;
}

/** Confirmation for a destructive or wide-reaching action (Delete, undo of a folder). */
export function ConfirmDialog({
  title,
  message,
  detail,
  confirmLabel,
  cancelLabel = "Cancel",
  tone = "default",
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  return (
    <Dialog
      title={title}
      onClose={onCancel}
      footer={
        <>
          <button
            type="button"
            autoFocus={tone === "danger"}
            onClick={onCancel}
            className={dialogSecondaryClass}
          >
            {cancelLabel}
          </button>
          <button
            type="button"
            autoFocus={tone !== "danger"}
            onClick={onConfirm}
            className={dialogPrimaryClass}
          >
            {confirmLabel}
          </button>
        </>
      }
    >
      <p className="m-0 text-base text-text-secondary">{showHidden(message)}</p>
      {detail === undefined ? null : (
        <p
          className={`mb-0 mt-3 rounded-lg border px-3 py-2 text-sm ${
            tone === "danger"
              ? "border-accent-tint-border bg-accent-tint text-text-secondary"
              : "border-border-default bg-surface-card text-text-subtle"
          }`}
        >
          {detail}
        </p>
      )}
    </Dialog>
  );
}
