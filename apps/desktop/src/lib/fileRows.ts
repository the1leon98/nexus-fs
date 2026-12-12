import type { FileEntryDto, FileKind as ProtocolFileKind } from "../generated/protocol";
import type { FileEntry, FileKind } from "../demo/demoData";
import { formatBytes } from "./fileList";
import { tagsToFileTags } from "./tags";

/** A row of the real Explorer: the demo display shape plus the protocol kind. */
export interface ExplorerFile extends FileEntry {
  /** What the core reported for the entry (`folder`, `file` or `link`). */
  readonly protocolKind: ProtocolFileKind;
  /** Stable identity from the index; keeps the selection through an external rename. */
  readonly uid: string | null;
}

/** Visual family and icon for a file extension. */
interface FileTypeInfo {
  readonly kind: FileKind;
  readonly icon: string;
}

const byExtension: Readonly<Record<string, FileTypeInfo>> = {
  docx: { kind: "document", icon: "docx" },
  doc: { kind: "document", icon: "docx" },
  odt: { kind: "document", icon: "odt" },
  pages: { kind: "document", icon: "pages" },
  md: { kind: "document", icon: "md" },
  txt: { kind: "document", icon: "txt" },
  pdf: { kind: "pdf", icon: "pdf" },
  jpg: { kind: "image", icon: "jpg" },
  jpeg: { kind: "image", icon: "jpg" },
  png: { kind: "image", icon: "png" },
  gif: { kind: "image", icon: "gif" },
  svg: { kind: "image", icon: "svg" },
  js: { kind: "code", icon: "js" },
  mjs: { kind: "code", icon: "js" },
  ts: { kind: "code", icon: "js" },
  tsx: { kind: "code", icon: "js" },
  jsx: { kind: "code", icon: "js" },
  html: { kind: "code", icon: "html" },
  css: { kind: "code", icon: "html" },
  json: { kind: "code", icon: "json" },
  py: { kind: "code", icon: "py" },
  ps1: { kind: "code", icon: "ps1" },
  ini: { kind: "code", icon: "ini" },
  log: { kind: "code", icon: "log" },
  csv: { kind: "spreadsheet", icon: "csv" },
  xlsx: { kind: "spreadsheet", icon: "xlsx" },
  xls: { kind: "spreadsheet", icon: "xlsx" },
  zip: { kind: "archive", icon: "zip" },
  rar: { kind: "archive", icon: "rar" },
  "7z": { kind: "archive", icon: "7z" },
  mp3: { kind: "audio", icon: "mp3" },
  wav: { kind: "audio", icon: "wav" },
  mp4: { kind: "video", icon: "mp4" },
  mkv: { kind: "video", icon: "mkv" },
  mov: { kind: "video", icon: "mov" },
  exe: { kind: "system", icon: "exe" },
  dll: { kind: "system", icon: "dll" },
  sys: { kind: "system", icon: "sys" },
  bat: { kind: "system", icon: "bat" },
  msi: { kind: "system", icon: "msi" },
  lnk: { kind: "system", icon: "lnk" },
};

const fallback: FileTypeInfo = { kind: "document", icon: "txt" };

/** Returns the extension without the dot, lowercased. */
export function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** Maps a file name to its approved icon key and visual family. */
export function fileTypeInfo(name: string): FileTypeInfo {
  return byExtension[extensionOf(name)] ?? fallback;
}

function sameDay(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

/** Formats a timestamp like the approved design ("Today, 09:42", "28 Nov 2026"). */
export function formatModified(unixMs: number, now = new Date()): string {
  const date = new Date(unixMs);
  if (Number.isNaN(date.getTime())) {
    return "—";
  }

  const time = new Intl.DateTimeFormat("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);

  if (sameDay(date, now)) {
    return `Today, ${time}`;
  }
  if (sameDay(date, yesterday)) {
    return `Yesterday, ${time}`;
  }
  return new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(date);
}

/** Converts one protocol entry into the display row used by the Explorer components. */
export function toExplorerFile(entry: FileEntryDto, now = new Date()): ExplorerFile {
  const type = fileTypeInfo(entry.name);
  const size = entry.size ?? null;

  return {
    id: entry.rel_path,
    name: entry.name,
    kind: type.kind,
    icon: type.icon,
    modifiedIso: new Date(entry.modified_at).toISOString(),
    modifiedLabel: formatModified(entry.modified_at, now),
    sizeBytes: size ?? 0,
    sizeLabel: size === null ? "—" : formatBytes(size),
    tags: tagsToFileTags(entry.tags),
    protocolKind: entry.kind,
    uid: entry.uid ?? null,
  };
}

/** The two most common extensions of a listing, uppercased for the folder cards. */
export function topExtensions(names: readonly string[], limit = 2): string[] {
  const counts = new Map<string, number>();
  for (const name of names) {
    const extension = extensionOf(name);
    if (extension.length === 0) {
      continue;
    }
    counts.set(extension, (counts.get(extension) ?? 0) + 1);
  }

  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .slice(0, limit)
    .map(([extension]) => extension.toUpperCase());
}

/** The two card labels for one folder listing; empty strings when it has no files. */
export function folderCardLabels(names: readonly string[]): readonly [string, string] {
  const extensions = topExtensions(names);
  return [extensions[0] ?? "", extensions[1] ?? ""];
}
