import { showHidden } from "./visibleText";
import type { FileEntry, FileKind } from "../demo/demoData";

/** Sortable table columns. */
export type SortKey = "name" | "modified" | "size" | "tags";
export type SortDirection = "asc" | "desc";

/** How a click changes the current selection. */
export type SelectionMode = "single" | "toggle" | "range";

/** Maps a file-type family to its token colour class (`color.filetype.*`). */
export const fileTypeTextClass: Record<FileKind, string> = {
  document: "text-filetype-document",
  pdf: "text-filetype-pdf",
  image: "text-filetype-image",
  code: "text-filetype-code",
  spreadsheet: "text-filetype-spreadsheet",
  archive: "text-filetype-archive",
  audio: "text-filetype-audio",
  video: "text-filetype-video",
  system: "text-filetype-system",
};

/** Public URL of an approved file-type icon. */
export function fileIconSrc(icon: string): string {
  return `/icons/filetypes/file-icon-${icon}.svg`;
}

/** Splits "Name.ext" into the visible base name and the extension including the dot. */
export function splitFileName(name: string): {
  base: string;
  extension: string;
} {
  const dot = name.lastIndexOf(".");
  if (dot <= 0) {
    return { base: showHidden(name), extension: "" };
  }
  return { base: showHidden(name.slice(0, dot)), extension: showHidden(name.slice(dot)) };
}

/** Formats a byte count using the same compact style as the design (KB/MB/GB). */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 KB";
  }
  const units = ["B", "KB", "MB", "GB", "TB"] as const;
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const rounded = value >= 10 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${units[unit]}`;
}

/**
 * Formats a selection total the way the design shows it ("2 selected · 3.0 MB"): whole MB/GB
 * values keep one decimal, while the per-file labels stay compact ("3 MB").
 */
export function formatSelectionBytes(bytes: number): string {
  return formatBytes(bytes).replace(/^(\d+) (MB|GB|TB)$/, "$1.0 $2");
}

function tagSortValue(file: FileEntry): string {
  return file.tags.map((tag) => tag.name).join(" ");
}

function compareFiles(a: FileEntry, b: FileEntry, key: SortKey): number {
  switch (key) {
    case "modified":
      return a.modifiedIso.localeCompare(b.modifiedIso);
    case "size":
      return a.sizeBytes - b.sizeBytes;
    case "tags":
      return tagSortValue(a).localeCompare(tagSortValue(b), "en", {
        sensitivity: "base",
      });
    case "name":
    default:
      return a.name.localeCompare(b.name, "en", {
        sensitivity: "base",
        numeric: true,
      });
  }
}

/**
 * Returns a new, sorted array. Ties fall back to the file name so the order stays stable when
 * two files share a timestamp or size.
 */
export function sortFiles(
  files: readonly FileEntry[],
  key: SortKey,
  direction: SortDirection,
): FileEntry[] {
  const factor = direction === "asc" ? 1 : -1;
  return [...files].sort((a, b) => {
    const primary = compareFiles(a, b, key);
    if (primary !== 0) {
      return factor * primary;
    }
    return factor * compareFiles(a, b, "name");
  });
}

/** The next sort direction when a column header is activated. */
export function nextSortDirection(
  currentKey: SortKey,
  currentDirection: SortDirection,
  clickedKey: SortKey,
): SortDirection {
  if (currentKey === clickedKey) {
    return currentDirection === "asc" ? "desc" : "asc";
  }
  return clickedKey === "name" ? "asc" : "desc";
}

/**
 * Computes the next selection.
 *
 * - `single`: replace the selection (plain click)
 * - `toggle`: add or remove one id (Ctrl/Cmd click, checkbox)
 * - `range`: replace with the inclusive range from the anchor to the target (Shift click)
 */
export function computeSelection(
  files: readonly FileEntry[],
  selected: readonly string[],
  anchorId: string | null,
  targetId: string,
  mode: SelectionMode,
): string[] {
  if (mode === "toggle") {
    return selected.includes(targetId)
      ? selected.filter((id) => id !== targetId)
      : [...selected, targetId];
  }

  if (mode === "range") {
    const ids = files.map((file) => file.id);
    const from = anchorId === null ? -1 : ids.indexOf(anchorId);
    const to = ids.indexOf(targetId);
    if (from === -1 || to === -1) {
      return [targetId];
    }
    const [start, end] = from <= to ? [from, to] : [to, from];
    return ids.slice(start, end + 1);
  }

  return [targetId];
}

/**
 * Index the keyboard works from: the focused entry if it is selected, otherwise the anchor,
 * otherwise the last selected entry. Returns -1 without a selection, so Enter opens nothing.
 *
 * The focused index alone is not enough: it starts at 0 when the view switches between list and
 * grid while the selection is kept.
 */
export function keyboardIndex(
  files: readonly { readonly id: string }[],
  selectedIds: readonly string[],
  anchorId: string | null,
  activeIndex: number,
): number {
  if (selectedIds.length === 0) {
    return -1;
  }
  const active = files[activeIndex];
  if (active !== undefined && selectedIds.includes(active.id)) {
    return activeIndex;
  }
  if (anchorId !== null && selectedIds.includes(anchorId)) {
    const anchorIndex = files.findIndex((file) => file.id === anchorId);
    if (anchorIndex >= 0) {
      return anchorIndex;
    }
  }
  for (let index = files.length - 1; index >= 0; index -= 1) {
    const file = files[index];
    if (file !== undefined && selectedIds.includes(file.id)) {
      return index;
    }
  }
  return -1;
}
