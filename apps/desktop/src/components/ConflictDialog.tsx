import { FileWarning, Files, Replace } from "lucide-react";
import { Dialog, dialogSecondaryClass } from "./Dialog";

interface ConflictDialogProps {
  readonly names: readonly string[];
  /** Whether every affected target is a file, so a file may replace a file. */
  readonly canReplace: boolean;
  readonly onSkip: () => void;
  readonly onRename: () => void;
  readonly onReplace: () => void;
  readonly onCancel: () => void;
}

/**
 * Conflict dialog for `ALREADY_EXISTS` (S5-10): keep both, replace, or skip.
 *
 * Replace is offered for a file over a file only; the core refuses a folder replacement. The hint
 * names the snapshot that keeps the replaced content recoverable (D-108).
 */
export function ConflictDialog({
  names,
  canReplace,
  onSkip,
  onRename,
  onReplace,
  onCancel,
}: ConflictDialogProps) {
  return (
    <Dialog
      wide
      title="Name already in use"
      description={
        names.length === 1
          ? "An entry with this name already exists in the target folder."
          : `${names.length} entries already exist in the target folder.`
      }
      onClose={onCancel}
      footer={
        <>
          <button type="button" onClick={onCancel} className={dialogSecondaryClass}>
            Cancel
          </button>
          <button type="button" onClick={onSkip} className={dialogSecondaryClass}>
            Skip
          </button>
          <button type="button" onClick={onRename} className={dialogSecondaryClass}>
            <Files size={14} strokeWidth={1.75} aria-hidden="true" />
            Keep both
          </button>
          <button
            type="button"
            onClick={onReplace}
            disabled={!canReplace}
            className="flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-medium text-text-strong hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Replace size={14} strokeWidth={1.75} aria-hidden="true" />
            Replace
          </button>
        </>
      }
    >
      <ul className="m-0 flex list-none flex-col gap-1 p-0">
        {names.map((name) => (
          <li
            key={name}
            className="flex items-center gap-2 rounded-md border border-border-default bg-surface-card px-2.5 py-1.5"
          >
            <FileWarning
              size={14}
              strokeWidth={1.75}
              aria-hidden="true"
              className="flex-none text-status-warning"
            />
            <span className="min-w-0 truncate text-base text-text-primary" title={name}>
              {name}
            </span>
          </li>
        ))}
      </ul>

      <dl className="mb-0 mt-4 grid grid-cols-[auto_1fr] gap-x-3 gap-y-2 text-sm">
        <dt className="text-text-faint">Keep both</dt>
        <dd className="m-0 text-text-secondary">
          The new entry gets a name like “name (2)”.
        </dd>
        <dt className="text-text-faint">Replace</dt>
        <dd className="m-0 text-text-secondary">
          {canReplace
            ? "Only a file over a file. NEXUS keeps a safety copy of the replaced file first, so the old content stays recoverable."
            : "Not available: only a file can replace another file, never a folder."}
        </dd>
        <dt className="text-text-faint">Skip</dt>
        <dd className="m-0 text-text-secondary">Leave the existing entry unchanged.</dd>
      </dl>
    </Dialog>
  );
}
