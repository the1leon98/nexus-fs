import { useState } from "react";
import type { FormEvent } from "react";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "./Dialog";

interface PromptDialogProps {
  readonly title: string;
  readonly label: string;
  readonly initialValue?: string;
  readonly confirmLabel: string;
  readonly onConfirm: (value: string) => void;
  readonly onCancel: () => void;
}

const INVALID_NAME = /[\\/:*?"<>|]/;

/** Small text dialog for a new name (New folder). */
export function PromptDialog({
  title,
  label,
  initialValue = "",
  confirmLabel,
  onConfirm,
  onCancel,
}: PromptDialogProps) {
  const [value, setValue] = useState(initialValue);
  const trimmed = value.trim();
  const problem =
    trimmed.length === 0
      ? "Enter a name."
      : INVALID_NAME.test(trimmed)
        ? 'A name cannot contain \\ / : * ? " < > |.'
        : null;

  function submit(event: FormEvent): void {
    event.preventDefault();
    if (problem !== null) {
      return;
    }
    onConfirm(trimmed);
  }

  return (
    <Dialog
      title={title}
      onClose={onCancel}
      footer={
        <>
          <button
            type="button"
            onClick={onCancel}
            className={dialogSecondaryClass}
          >
            Cancel
          </button>
          <button
            type="submit"
            form="prompt-dialog-form"
            disabled={problem !== null}
            className={dialogPrimaryClass}
          >
            {confirmLabel}
          </button>
        </>
      }
    >
      <form
        id="prompt-dialog-form"
        onSubmit={submit}
        className="flex flex-col gap-2"
      >
        <label
          htmlFor="prompt-dialog-input"
          className="text-sm text-text-faint"
        >
          {label}
        </label>
        <input
          id="prompt-dialog-input"
          aria-label={label}
          value={value}
          autoFocus
          // The suggested name is selected, so typing replaces it.
          onFocus={(event) => event.currentTarget.select()}
          onChange={(event) => setValue(event.target.value)}
          onKeyDown={(event) => {
            // File shortcuts must not see the typing; Escape still reaches the dialog to cancel.
            if (event.key !== "Escape") {
              event.stopPropagation();
            }
          }}
          className="h-8 rounded-lg border border-border-strong bg-surface-input px-2.5 text-base text-text-primary outline-none focus:border-focus-ring"
        />
        {problem === null ? null : (
          <p className="m-0 text-sm text-text-subtle">{problem}</p>
        )}
      </form>
    </Dialog>
  );
}
