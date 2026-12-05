import type { CSSProperties, MouseEvent } from "react";
import { Check } from "lucide-react";
import type { FileEntry } from "../demo/demoData";
import { computeSelection, fileTypeTextClass, splitFileName } from "../lib/fileList";
import { FileIcon } from "./FileIcon";

const GRID_STYLE: CSSProperties = {
  gridTemplateColumns: "repeat(auto-fill, minmax(200px, 1fr))",
};

interface FileGridProps {
  readonly files: readonly FileEntry[];
  readonly selectedIds: readonly string[];
  readonly anchorId: string | null;
  readonly onSelectionChange: (ids: string[], anchorId: string | null) => void;
  readonly onOpen: (file: FileEntry) => void;
  readonly onContextMenu: (file: FileEntry, position: { x: number; y: number }) => void;
}

/** Grid view of the file list (UI_SPEC.md 4.2, `explorer-grid.png`). */
export function FileGrid({
  files,
  selectedIds,
  anchorId,
  onSelectionChange,
  onOpen,
  onContextMenu,
}: FileGridProps) {
  function selectFile(file: FileEntry, event: MouseEvent<HTMLElement>) {
    const mode = event.shiftKey ? "range" : event.ctrlKey || event.metaKey ? "toggle" : "single";
    onSelectionChange(
      computeSelection(files, selectedIds, anchorId, file.id, mode),
      mode === "toggle" ? anchorId : file.id,
    );
  }

  return (
    <div role="list" aria-label="Files" style={GRID_STYLE} className="grid gap-3">
      {files.map((file) => {
        const selected = selectedIds.includes(file.id);
        const { base, extension } = splitFileName(file.name);
        return (
          <div
            key={file.id}
            role="listitem"
            data-file-id={file.id}
            aria-selected={selected}
            onClick={(event) => selectFile(file, event)}
            onDoubleClick={() => onOpen(file)}
            onContextMenu={(event) => {
              event.preventDefault();
              onContextMenu(file, { x: event.clientX, y: event.clientY });
            }}
            className={`relative flex min-h-[180px] cursor-default flex-col gap-3 rounded-xl border p-3 ${
              selected
                ? "border-text-placeholder bg-surface-selected"
                : "border-border-default bg-surface-card hover:border-border-strong hover:bg-surface-hover"
            }`}
          >
            <div className="flex items-start justify-between">
              <label
                className="flex h-4 w-4 cursor-pointer items-center justify-center"
                onClick={(event) => event.stopPropagation()}
              >
                <input
                  type="checkbox"
                  className="sr-only"
                  checked={selected}
                  aria-label={`Select ${file.name}`}
                  onChange={() =>
                    onSelectionChange(
                      computeSelection(files, selectedIds, anchorId, file.id, "toggle"),
                      file.id,
                    )
                  }
                />
                <span
                  className={`flex h-4 w-4 items-center justify-center rounded-[4px] border ${
                    selected
                      ? "border-text-subtle bg-surface-hover-strong text-text-primary"
                      : "border-border-strong bg-transparent"
                  }`}
                >
                  {selected ? <Check size={11} strokeWidth={3} aria-hidden="true" /> : null}
                </span>
              </label>
              {file.approvalAgent ? (
                <span className="flex h-5 items-center gap-1 rounded-xs border border-accent-tint-border bg-accent-tint px-1.5 text-xs text-text-secondary">
                  <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-accent-default" />
                  Pending
                </span>
              ) : null}
            </div>

            <div className="flex flex-1 items-center justify-center">
              <FileIcon icon={file.icon} size={56} />
            </div>

            <div className="flex flex-col gap-1">
              <span className="truncate text-base text-text-primary" title={file.name}>
                {base}
                <span className={fileTypeTextClass[file.kind]}>{extension}</span>
              </span>
              <span className="truncate text-sm text-text-faint">
                {`${file.sizeLabel} · ${file.modifiedLabel}`}
              </span>
            </div>
          </div>
        );
      })}
    </div>
  );
}
