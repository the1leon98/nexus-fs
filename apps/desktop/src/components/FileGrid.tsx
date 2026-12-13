import { useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent, MouseEvent } from "react";
import { Check } from "lucide-react";
import type { FileEntry } from "../demo/demoData";
import {
  computeSelection,
  fileTypeTextClass,
  keyboardIndex,
  splitFileName,
} from "../lib/fileList";
import { FileIcon } from "./FileIcon";
import { RenameField } from "./RenameField";

const GRID_STYLE: CSSProperties = {
  gridTemplateColumns: "repeat(auto-fill, minmax(200px, 1fr))",
};

interface FileGridProps {
  readonly files: readonly FileEntry[];
  readonly selectedIds: readonly string[];
  readonly anchorId: string | null;
  /** The whole folder is selected, including rows that are not loaded yet (S6-00). */
  readonly allSelected?: boolean;
  readonly onSelectionChange: (ids: string[], anchorId: string | null) => void;
  /** Selects every entry of the folder without loading the rest of the listing (Ctrl+A). */
  readonly onSelectAll?: () => void;
  readonly onOpen: (file: FileEntry) => void;
  readonly onContextMenu: (
    file: FileEntry,
    position: { x: number; y: number },
  ) => void;
  readonly renamingId?: string | null;
  readonly onRenameSubmit?: (file: FileEntry, name: string) => void;
  readonly onRenameCancel?: () => void;
}

/** Grid view of the file list (UI_SPEC.md 4.2, `explorer-grid.png`). */
export function FileGrid({
  files,
  selectedIds,
  anchorId,
  allSelected = false,
  onSelectionChange,
  onSelectAll,
  onOpen,
  onContextMenu,
  renamingId = null,
  onRenameSubmit,
  onRenameCancel,
}: FileGridProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);

  /** Used columns of the CSS grid, so Up/Down move one visual row. */
  function columnCount(): number {
    const element = containerRef.current;
    if (element === null) {
      return 1;
    }
    const columns = getComputedStyle(element).gridTemplateColumns;
    // A real browser resolves the tracks to pixels; jsdom keeps the authored value.
    if (columns === "" || columns === "none" || columns.includes("repeat(")) {
      return 1;
    }
    const count = columns.split(/\s+/).filter((part) => part.length > 0).length;
    return Math.max(1, count);
  }

  function selectFile(file: FileEntry, event: MouseEvent<HTMLElement>) {
    containerRef.current?.focus();
    const index = files.findIndex((entry) => entry.id === file.id);
    if (index >= 0) {
      setActiveIndex(index);
    }
    const mode = event.shiftKey
      ? "range"
      : event.ctrlKey || event.metaKey
        ? "toggle"
        : "single";
    onSelectionChange(
      computeSelection(files, selectedIds, anchorId, file.id, mode),
      mode === "toggle" ? anchorId : file.id,
    );
  }

  function toggleFile(file: FileEntry) {
    containerRef.current?.focus();
    const index = files.findIndex((entry) => entry.id === file.id);
    if (index >= 0) {
      setActiveIndex(index);
    }
    onSelectionChange(
      computeSelection(files, selectedIds, anchorId, file.id, "toggle"),
      file.id,
    );
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.target !== event.currentTarget) {
      return;
    }
    const ctrl = event.ctrlKey || event.metaKey;
    const current = keyboardIndex(files, selectedIds, anchorId, activeIndex);

    // F2, Del, Ctrl+C, Ctrl+Shift+M and Ctrl+Z stay without effect until Sprint 5.
    if (
      ctrl &&
      !event.altKey &&
      !event.shiftKey &&
      event.key.toLowerCase() === "a"
    ) {
      event.preventDefault();
      if (allSelected || files.every((file) => selectedIds.includes(file.id))) {
        onSelectionChange([], null);
      } else if (onSelectAll) {
        onSelectAll();
      } else {
        onSelectionChange(
          files.map((file) => file.id),
          files[0]?.id ?? null,
        );
      }
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      setActiveIndex(0);
      onSelectionChange([], null);
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const file = current >= 0 ? files[current] : undefined;
      if (file) {
        onOpen(file);
      }
      return;
    }

    const step =
      event.key === "ArrowLeft"
        ? -1
        : event.key === "ArrowRight"
          ? 1
          : event.key === "ArrowUp"
            ? -columnCount()
            : event.key === "ArrowDown"
              ? columnCount()
              : 0;
    if (step === 0 || files.length === 0) {
      return;
    }
    event.preventDefault();
    const next =
      current < 0
        ? step > 0
          ? 0
          : files.length - 1
        : Math.min(Math.max(current + step, 0), files.length - 1);
    const file = files[next];
    if (!file) {
      return;
    }
    setActiveIndex(next);
    const items =
      containerRef.current?.querySelectorAll<HTMLElement>("[data-file-id]");
    for (const item of items ?? []) {
      if (
        item.dataset.fileId === file.id &&
        typeof item.scrollIntoView === "function"
      ) {
        item.scrollIntoView({ block: "nearest" });
      }
    }
    if (event.shiftKey) {
      const anchor =
        anchorId ?? (current >= 0 ? files[current]?.id : undefined) ?? file.id;
      onSelectionChange(
        computeSelection(files, selectedIds, anchor, file.id, "range"),
        anchor,
      );
    } else {
      onSelectionChange([file.id], file.id);
    }
  }

  return (
    <div
      ref={containerRef}
      role="list"
      aria-label="Files"
      tabIndex={0}
      onKeyDown={onKeyDown}
      style={GRID_STYLE}
      className="grid gap-3"
    >
      {files.map((file) => {
        const selected = allSelected || selectedIds.includes(file.id);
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
              // Like Explorer: a right click outside the selection selects exactly this card.
              if (!selected) {
                setActiveIndex(files.findIndex((entry) => entry.id === file.id));
                onSelectionChange([file.id], file.id);
              }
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
                  onChange={() => toggleFile(file)}
                />
                <span
                  className={`flex h-4 w-4 items-center justify-center rounded-[4px] border ${
                    selected
                      ? "border-text-subtle bg-surface-hover-strong text-text-primary"
                      : "border-border-strong bg-transparent"
                  }`}
                >
                  {selected ? (
                    <Check size={11} strokeWidth={3} aria-hidden="true" />
                  ) : null}
                </span>
              </label>
              {file.approvalAgent ? (
                <span className="flex h-5 items-center gap-1 rounded-xs border border-accent-tint-border bg-accent-tint px-1.5 text-xs text-text-secondary">
                  <span
                    aria-hidden="true"
                    className="h-1.5 w-1.5 rounded-full bg-accent-default"
                  />
                  Pending
                </span>
              ) : null}
            </div>

            <div className="flex flex-1 items-center justify-center">
              <FileIcon icon={file.icon} size={56} />
            </div>

            <div className="flex flex-col gap-1">
              {renamingId === file.id && onRenameSubmit && onRenameCancel ? (
                <RenameField
                  initialName={file.name}
                  onSubmit={(name) => onRenameSubmit(file, name)}
                  onCancel={onRenameCancel}
                />
              ) : (
                <span
                  className="truncate text-base text-text-primary"
                  title={file.name}
                >
                  {base}
                  <span className={fileTypeTextClass[file.kind]}>
                    {extension}
                  </span>
                </span>
              )}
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
