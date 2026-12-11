import type { FileEntry } from "../demo/demoData";
import { usePreview } from "../data/usePreview";
import { FileIcon } from "./FileIcon";

interface PreviewProps {
  readonly rootId: string | null;
  readonly file: FileEntry;
}

/**
 * Read-only preview for the selected file (D-139).
 *
 * Text is rendered as text, images only through a `data:` URL in `<img>`. Nothing from the file
 * is inserted as markup, and no `iframe` or object URL is used.
 */
export function Preview({ rootId, file }: PreviewProps) {
  const state = usePreview(rootId, file.id, file.name, file.sizeBytes);

  return (
    <div
      data-preview={state.status}
      className="flex min-h-[150px] max-h-[220px] w-full items-center justify-center overflow-hidden rounded-xl border border-border-default bg-surface-inset p-3"
    >
      {state.status === "image" ? (
        <img
          src={state.dataUrl}
          alt={`Preview of ${file.name}`}
          className="max-h-[196px] max-w-full object-contain"
        />
      ) : null}

      {state.status === "text" ? (
        <div className="flex h-full max-h-[196px] w-full flex-col gap-1">
          <pre
            aria-label={`Text preview of ${file.name}`}
            className="m-0 min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words font-mono text-sm leading-5 text-text-secondary"
          >
            {state.text}
          </pre>
          {state.truncated ? (
            <span className="flex-none text-2xs text-text-faint">
              Showing the first 64 KB.
            </span>
          ) : null}
        </div>
      ) : null}

      {state.status === "loading" || state.status === "idle" ? (
        <span className="text-sm text-text-faint">Loading preview…</span>
      ) : null}

      {state.status === "note" ? (
        <span className="flex flex-col items-center gap-2 text-center">
          <FileIcon icon={file.icon} size={48} />
          <span className="text-sm text-text-faint">{state.message}</span>
        </span>
      ) : null}
    </div>
  );
}
