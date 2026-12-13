import { useEffect, useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent, MouseEvent } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronsUpDown,
  Minus,
  MoreHorizontal,
} from "lucide-react";
import type { FileEntry } from "../demo/demoData";
import {
  computeSelection,
  fileTypeTextClass,
  keyboardIndex,
  splitFileName,
  type SortDirection,
} from "../lib/fileList";
import { FileIcon } from "./FileIcon";
import { RenameField } from "./RenameField";
import { TagChip } from "./TagChip";

/** Columns the core can sort by and the table shows (API.md 5). */
export type FileTableSortKey = "name" | "modified" | "size";

/** Shared column template so the header and every row stay aligned. */
const GRID_STYLE: CSSProperties = {
  gridTemplateColumns: "40px minmax(0, 1fr) 150px 100px 160px 44px",
};

/** From this row count on the body is virtualized (UI_SPEC.md 3.6). */
const VIRTUALIZE_FROM = 200;

interface FileTableProps {
  readonly files: readonly FileEntry[];
  readonly selectedIds: readonly string[];
  readonly anchorId: string | null;
  /** The whole folder is selected, including rows that are not loaded yet (S6-00). */
  readonly allSelected?: boolean;
  readonly sortKey: FileTableSortKey;
  readonly sortDirection: SortDirection;
  readonly onSelectionChange: (ids: string[], anchorId: string | null) => void;
  /** Selects every entry of the folder without loading the rest of the listing (Ctrl+A). */
  readonly onSelectAll?: () => void;
  readonly onSortChange: (
    key: FileTableSortKey,
    direction: SortDirection,
  ) => void;
  readonly onOpen: (file: FileEntry) => void;
  readonly onContextMenu: (
    file: FileEntry,
    position: { x: number; y: number },
  ) => void;
  readonly onLoadMore?: () => void;
  readonly loadingMore?: boolean;
  readonly emptyMessage?: string;
  /** Row whose name is edited inline (F2). */
  readonly renamingId?: string | null;
  readonly onRenameSubmit?: (file: FileEntry, name: string) => void;
  readonly onRenameCancel?: () => void;
}

/** Sortable, multi-selectable file table (UI_SPEC.md 3.6). */
export function FileTable({
  files,
  selectedIds,
  anchorId,
  allSelected = false,
  sortKey,
  sortDirection,
  onSelectionChange,
  onSelectAll,
  onSortChange,
  onOpen,
  onContextMenu,
  onLoadMore,
  loadingMore = false,
  emptyMessage,
  renamingId = null,
  onRenameSubmit,
  onRenameCancel,
}: FileTableProps) {
  const [activeIndex, setActiveIndex] = useState(0);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const gridRef = useRef<HTMLDivElement | null>(null);
  const virtualized = files.length >= VIRTUALIZE_FROM;

  const virtualizer = useVirtualizer({
    count: files.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 42,
    overscan: 10,
    enabled: virtualized,
  });

  useEffect(() => {
    if (activeIndex >= files.length) {
      setActiveIndex(Math.max(0, files.length - 1));
    }
  }, [activeIndex, files.length]);

  const allLoadedSelected =
    files.length > 0 && files.every((file) => selectedIds.includes(file.id));
  const someSelected =
    !allLoadedSelected && files.some((file) => selectedIds.includes(file.id));

  function selectFile(file: FileEntry, event: MouseEvent<HTMLElement>) {
    gridRef.current?.focus();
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
    gridRef.current?.focus();
    onSelectionChange(
      computeSelection(files, selectedIds, anchorId, file.id, "toggle"),
      file.id,
    );
  }

  function toggleAll() {
    if (allSelected || allLoadedSelected) {
      onSelectionChange([], null);
    } else if (onSelectAll) {
      onSelectAll();
    } else {
      onSelectionChange(
        files.map((file) => file.id),
        files[0]?.id ?? null,
      );
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.target !== event.currentTarget) {
      return;
    }
    const ctrl = event.ctrlKey || event.metaKey;
    const current = keyboardIndex(files, selectedIds, anchorId, activeIndex);

    // F2, Del, Ctrl+C, Ctrl+Shift+M and Ctrl+Z stay without effect until Sprint 5. They are not
    // handled here so no silent action can start.
    if (
      ctrl &&
      !event.altKey &&
      !event.shiftKey &&
      event.key.toLowerCase() === "a"
    ) {
      event.preventDefault();
      toggleAll();
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      setActiveIndex(0);
      onSelectionChange([], null);
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (files.length === 0) {
        return;
      }
      const delta = event.key === "ArrowDown" ? 1 : -1;
      const next =
        current < 0
          ? event.key === "ArrowDown"
            ? 0
            : files.length - 1
          : Math.min(Math.max(current + delta, 0), files.length - 1);
      const file = files[next];
      if (!file) {
        return;
      }
      setActiveIndex(next);
      if (virtualized) {
        virtualizer.scrollToIndex(next);
      }
      if (event.shiftKey) {
        const anchor =
          anchorId ??
          (current >= 0 ? files[current]?.id : undefined) ??
          file.id;
        onSelectionChange(
          computeSelection(files, selectedIds, anchor, file.id, "range"),
          anchor,
        );
      } else {
        onSelectionChange([file.id], file.id);
      }
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const file = current >= 0 ? files[current] : undefined;
      if (file) {
        onOpen(file);
      }
    }
  }

  function renderRow(file: FileEntry, style?: CSSProperties) {
    const selected = allSelected || selectedIds.includes(file.id);
    const { base, extension } = splitFileName(file.name);

    return (
      <div
        key={file.id}
        role="row"
        aria-selected={selected}
        data-file-id={file.id}
        style={{ ...GRID_STYLE, ...style }}
        onClick={(event) => selectFile(file, event)}
        onDoubleClick={() => onOpen(file)}
        onContextMenu={(event) => {
          event.preventDefault();
          // A right click on a row outside the selection selects exactly this row, like Explorer.
          // A right click inside the selection keeps the multi-selection.
          if (!selected) {
            setActiveIndex(files.findIndex((entry) => entry.id === file.id));
            onSelectionChange([file.id], file.id);
          }
          onContextMenu(file, { x: event.clientX, y: event.clientY });
        }}
        className={`grid h-table-row cursor-default items-center gap-2 border-b border-border-subtle px-3 last:border-b-0 ${
          selected ? "bg-surface-selected" : "hover:bg-surface-hover"
        }`}
      >
        <div role="gridcell" className="flex items-center">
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
        </div>

        <div role="gridcell" className="flex min-w-0 items-center gap-2">
          <FileIcon icon={file.icon} />
          {renamingId === file.id && onRenameSubmit && onRenameCancel ? (
            <RenameField
              initialName={file.name}
              onSubmit={(name) => onRenameSubmit(file, name)}
              onCancel={onRenameCancel}
            />
          ) : (
            <>
              <span
                className="min-w-0 truncate text-text-primary"
                title={file.name}
              >
                {base}
                <span className={fileTypeTextClass[file.kind]}>{extension}</span>
              </span>
              {file.approvalAgent ? (
                <span className="flex h-5 flex-none items-center gap-1 rounded-xs border border-accent-tint-border bg-accent-tint px-1.5 text-xs text-text-secondary">
                  <span
                    aria-hidden="true"
                    className="h-1.5 w-1.5 rounded-full bg-accent-default"
                  />
                  {`${file.approvalAgent} · needs approval`}
                </span>
              ) : null}
            </>
          )}
        </div>

        <div role="gridcell" className="truncate text-text-secondary">
          {file.modifiedLabel}
        </div>
        <div role="gridcell" className="truncate text-text-secondary">
          {file.sizeLabel}
        </div>
        <div
          role="gridcell"
          className="flex min-w-0 items-center gap-1.5 overflow-hidden"
        >
          {file.tags.map((tag) => (
            <TagChip
              key={tag.id ?? tag.name}
              name={tag.name}
              color={tag.color}
              hex={tag.hex}
            />
          ))}
        </div>
        <div role="gridcell" className="flex justify-end">
          <button
            type="button"
            aria-label={`Actions for ${file.name}`}
            onClick={(event) => {
              event.stopPropagation();
              const rect = event.currentTarget.getBoundingClientRect();
              onContextMenu(file, { x: rect.left, y: rect.bottom + 4 });
            }}
            className="flex h-7 w-7 items-center justify-center rounded-md text-text-placeholder hover:bg-surface-hover-strong hover:text-text-primary"
          >
            <MoreHorizontal size={16} strokeWidth={1.75} aria-hidden="true" />
          </button>
        </div>
      </div>
    );
  }

  return (
    <div
      ref={gridRef}
      role="grid"
      aria-label="Files"
      aria-rowcount={files.length + 1}
      tabIndex={0}
      onKeyDown={onKeyDown}
      className="overflow-hidden rounded-xl border border-border-default bg-surface-panel"
    >
      <div
        role="row"
        style={GRID_STYLE}
        className="grid h-9 items-center gap-2 border-b border-border-default bg-surface-panel px-3 text-sm text-text-faint"
      >
        <div role="columnheader" className="flex items-center">
          <button
            type="button"
            role="checkbox"
            aria-label="Select all files"
            aria-checked={
              allSelected || allLoadedSelected
                ? "true"
                : someSelected
                  ? "mixed"
                  : "false"
            }
            onClick={toggleAll}
            className={`flex h-4 w-4 items-center justify-center rounded-[4px] border ${
              allSelected || allLoadedSelected || someSelected
                ? "border-text-subtle bg-surface-hover-strong text-text-primary"
                : "border-border-strong bg-transparent hover:border-text-placeholder"
            }`}
          >
            {allSelected || allLoadedSelected ? (
              <Check size={11} strokeWidth={3} aria-hidden="true" />
            ) : someSelected ? (
              <Minus size={11} strokeWidth={3} aria-hidden="true" />
            ) : null}
          </button>
        </div>
        <SortHeader
          label="Name"
          column="name"
          sortKey={sortKey}
          sortDirection={sortDirection}
          onSortChange={onSortChange}
        />
        <SortHeader
          label="Modified"
          column="modified"
          sortKey={sortKey}
          sortDirection={sortDirection}
          onSortChange={onSortChange}
        />
        <SortHeader
          label="Size"
          column="size"
          sortKey={sortKey}
          sortDirection={sortDirection}
          onSortChange={onSortChange}
        />
        <div role="columnheader" className="text-sm text-text-faint">
          Tags
        </div>
        <div role="columnheader" aria-label="Row actions" />
      </div>

      {files.length === 0 && emptyMessage ? (
        <div className="px-4 py-8 text-center text-base text-text-placeholder">
          {emptyMessage}
        </div>
      ) : virtualized ? (
        <div
          ref={scrollRef}
          className="max-h-[560px] overflow-auto"
          onScroll={(event) => {
            const element = event.currentTarget;
            if (
              onLoadMore &&
              element.scrollHeight - element.scrollTop - element.clientHeight <
                240
            ) {
              onLoadMore();
            }
          }}
        >
          <div
            style={{ height: virtualizer.getTotalSize(), position: "relative" }}
          >
            {virtualizer.getVirtualItems().map((item) => {
              const file = files[item.index];
              if (!file) {
                return null;
              }
              return renderRow(file, {
                position: "absolute",
                top: 0,
                left: 0,
                right: 0,
                height: item.size,
                transform: `translateY(${item.start}px)`,
              });
            })}
          </div>
        </div>
      ) : (
        files.map((file) => renderRow(file))
      )}
      {loadingMore ? (
        <div className="px-4 py-2 text-center text-sm text-text-placeholder">
          Loading more…
        </div>
      ) : null}
    </div>
  );
}

function SortHeader({
  label,
  column,
  sortKey,
  sortDirection,
  onSortChange,
}: {
  label: string;
  column: FileTableSortKey;
  sortKey: FileTableSortKey;
  sortDirection: SortDirection;
  onSortChange: (key: FileTableSortKey, direction: SortDirection) => void;
}) {
  const active = sortKey === column;
  const nextDirection: SortDirection =
    sortKey === column
      ? sortDirection === "asc"
        ? "desc"
        : "asc"
      : column === "name"
        ? "asc"
        : "desc";
  return (
    <div
      role="columnheader"
      aria-sort={
        active ? (sortDirection === "asc" ? "ascending" : "descending") : "none"
      }
    >
      <button
        type="button"
        onClick={() => onSortChange(column, nextDirection)}
        className="flex items-center gap-1 rounded-xs text-sm text-text-faint hover:text-text-secondary"
      >
        {label}
        {active ? (
          sortDirection === "asc" ? (
            <ArrowUp size={12} strokeWidth={2} aria-hidden="true" />
          ) : (
            <ArrowDown size={12} strokeWidth={2} aria-hidden="true" />
          )
        ) : (
          <ChevronsUpDown
            size={12}
            strokeWidth={2}
            aria-hidden="true"
            className="opacity-60"
          />
        )}
      </button>
    </div>
  );
}
