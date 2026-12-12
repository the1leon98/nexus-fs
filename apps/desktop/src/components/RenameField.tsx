import { useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { Check, X } from "lucide-react";

interface RenameFieldProps {
  readonly initialName: string;
  readonly onSubmit: (name: string) => void;
  readonly onCancel: () => void;
  readonly label?: string;
}

/**
 * Inline rename field (UI_SPEC.md 5, F2).
 *
 * It is a real text input, so the global file shortcuts (Delete, Ctrl+C, Ctrl+Z …) ignore the keys
 * while it owns the focus. Enter confirms, Escape cancels.
 */
export function RenameField({
  initialName,
  onSubmit,
  onCancel,
  label = "New name",
}: RenameFieldProps) {
  const [value, setValue] = useState(initialName);
  const done = useRef(false);
  const input = useRef<HTMLInputElement | null>(null);

  function submit(): void {
    if (done.current) {
      return;
    }
    done.current = true;
    onSubmit(value);
  }

  function cancel(): void {
    if (done.current) {
      return;
    }
    done.current = true;
    onCancel();
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>): void {
    // Keep every shortcut of the Explorer and the shell away from the text field.
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      submit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      cancel();
    }
  }

  return (
    <span
      className="flex min-w-0 flex-1 items-center gap-1"
      onClick={(event) => event.stopPropagation()}
    >
      <input
        ref={input}
        aria-label={label}
        value={value}
        autoFocus
        onFocus={(event) => event.currentTarget.select()}
        onChange={(event) => setValue(event.target.value)}
        onKeyDown={onKeyDown}
        onBlur={() => {
          // A click on the confirm button fires before the blur; the ref keeps one action only.
          if (!done.current) {
            submit();
          }
        }}
        className="h-7 min-w-0 flex-1 rounded-md border border-focus-ring bg-surface-input px-2 text-base text-text-primary outline-none"
      />
      <button
        type="button"
        aria-label="Save name"
        onMouseDown={(event) => event.preventDefault()}
        onClick={submit}
        className="flex h-7 w-7 flex-none items-center justify-center rounded-md text-status-success hover:bg-surface-hover-strong"
      >
        <Check size={14} strokeWidth={2} aria-hidden="true" />
      </button>
      <button
        type="button"
        aria-label="Cancel rename"
        onMouseDown={(event) => event.preventDefault()}
        onClick={cancel}
        className="flex h-7 w-7 flex-none items-center justify-center rounded-md text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
      >
        <X size={14} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}
