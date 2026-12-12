import type { SearchHitDto } from "../generated/protocol";

/** How the Search page queries the core (UI_SPEC.md 4.3). */
export type SearchMode = "both" | "name" | "content";

/** Time ranges of the Modified filter. */
export type ModifiedRange = "any" | "today" | "week" | "month";

/** Size ranges of the Size filter. */
export type SizeRange = "any" | "small" | "medium" | "large";

/** A search hit with both match kinds merged (name hits keep their order). */
export interface SearchHit extends SearchHitDto {
  /** Whether the name matched. */
  readonly nameMatch: boolean;
  /** Whether the content matched. */
  readonly contentMatch: boolean;
}

/** One checkbox group of the Type filter with the extensions it covers. */
export interface TypeGroup {
  readonly id: string;
  readonly label: string;
  readonly extensions: readonly string[];
}

/** Fixed type groups; a hit is counted in the group that owns its extension. */
export const TYPE_GROUPS: readonly TypeGroup[] = [
  {
    id: "documents",
    label: "Documents",
    extensions: ["docx", "doc", "odt", "pages", "md", "txt", "rtf"],
  },
  { id: "pdf", label: "PDF", extensions: ["pdf"] },
  {
    id: "images",
    label: "Images",
    extensions: ["jpg", "jpeg", "png", "gif", "webp", "bmp", "ico", "svg", "raw", "ai"],
  },
  {
    id: "code",
    label: "Code",
    extensions: ["js", "mjs", "ts", "tsx", "jsx", "html", "css", "json", "py", "ps1", "ini", "log", "md"],
  },
  { id: "spreadsheets", label: "Spreadsheets", extensions: ["xlsx", "xls", "csv"] },
  { id: "archives", label: "Archives", extensions: ["zip", "rar", "7z", "tar", "gz"] },
  { id: "audio", label: "Audio", extensions: ["mp3", "wav", "flac", "ogg"] },
  { id: "video", label: "Video", extensions: ["mp4", "mkv", "mov", "avi", "webm"] },
];

/** Stable key of a hit across the two search methods. */
export function hitKey(hit: Pick<SearchHitDto, "root_id" | "rel_path">): string {
  return `${hit.root_id}\u0000${hit.rel_path}`;
}

/**
 * Merges the name and content hits: name hits come first in their order, content-only hits follow,
 * and an entry that matched both appears once with both badges.
 */
export function mergeSearchHits(
  nameHits: readonly SearchHitDto[],
  contentHits: readonly SearchHitDto[],
): SearchHit[] {
  const merged = new Map<string, SearchHit>();
  const order: string[] = [];

  for (const hit of nameHits) {
    const key = hitKey(hit);
    if (!merged.has(key)) {
      order.push(key);
    }
    const current = merged.get(key);
    merged.set(key, {
      ...hit,
      nameMatch: true,
      contentMatch: current?.contentMatch ?? false,
    });
  }

  for (const hit of contentHits) {
    const key = hitKey(hit);
    const current = merged.get(key);
    if (current === undefined) {
      order.push(key);
      merged.set(key, { ...hit, nameMatch: false, contentMatch: true });
    } else {
      merged.set(key, { ...current, contentMatch: true });
    }
  }

  return order
    .map((key) => merged.get(key))
    .filter((hit): hit is SearchHit => hit !== undefined);
}

/** Merges the `type_counts` of both searches without counting a shared extension twice. */
export function mergeTypeCounts(
  a: Readonly<Record<string, number>>,
  b: Readonly<Record<string, number>>,
): Record<string, number> {
  const merged: Record<string, number> = { ...a };
  for (const [extension, count] of Object.entries(b)) {
    merged[extension] = Math.max(merged[extension] ?? 0, count);
  }
  return merged;
}

/** Counts the type groups from `type_counts`; "Other" collects extensions outside the groups. */
export function typeGroupCounts(counts: Readonly<Record<string, number>>): readonly {
  readonly group: TypeGroup;
  readonly count: number;
}[] {
  const covered = new Set<string>();
  const rows = TYPE_GROUPS.map((group) => {
    let count = 0;
    for (const extension of group.extensions) {
      covered.add(extension);
      count += counts[extension] ?? 0;
    }
    return { group, count };
  });
  const other = Object.entries(counts)
    .filter(([extension]) => !covered.has(extension))
    .reduce((sum, [, value]) => sum + value, 0);
  return other > 0
    ? [...rows, { group: { id: "other", label: "Other", extensions: [] }, count: other }]
    : rows;
}

/** Splits text into plain and matching parts for the highlighted search term. */
export function highlightParts(
  text: string,
  query: string,
): readonly { readonly text: string; readonly match: boolean }[] {
  const needle = query.trim();
  if (needle.length === 0) {
    return [{ text, match: false }];
  }
  const lower = text.toLocaleLowerCase("en");
  const target = needle.toLocaleLowerCase("en");
  const parts: { text: string; match: boolean }[] = [];
  let index = 0;
  while (index < text.length) {
    const found = lower.indexOf(target, index);
    if (found < 0) {
      parts.push({ text: text.slice(index), match: false });
      break;
    }
    if (found > index) {
      parts.push({ text: text.slice(index, found), match: false });
    }
    parts.push({ text: text.slice(found, found + needle.length), match: true });
    index = found + needle.length;
  }
  return parts.length === 0 ? [{ text, match: false }] : parts;
}

/** One context line around the first match inside the first 64 KiB of a file. */
export interface SnippetParts {
  readonly before: string;
  readonly match: string;
  readonly after: string;
  readonly leadingEllipsis: boolean;
  readonly trailingEllipsis: boolean;
}

/** Characters of context shown on each side of the match. */
const SNIPPET_RADIUS = 90;

/** Finds the first occurrence of the search term and returns the surrounding line. */
export function snippetFor(content: string, query: string): SnippetParts | null {
  const words = query
    .replace(/["*]/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  const needle = words[0] ?? "";
  if (needle.length === 0) {
    return null;
  }
  const lower = content.toLocaleLowerCase("en");
  const found = lower.indexOf(needle.toLocaleLowerCase("en"));
  if (found < 0) {
    return null;
  }

  const lineStart = content.lastIndexOf("\n", found) + 1;
  const lineEndRaw = content.indexOf("\n", found + needle.length);
  const lineEnd = lineEndRaw < 0 ? content.length : lineEndRaw;
  const line = content.slice(lineStart, lineEnd).replace(/\r$/, "");
  const matchInLine = found - lineStart;
  const from = Math.max(0, matchInLine - SNIPPET_RADIUS);
  const to = Math.min(line.length, matchInLine + needle.length + SNIPPET_RADIUS);

  return {
    before: line.slice(from, matchInLine),
    match: line.slice(matchInLine, matchInLine + needle.length),
    after: line.slice(matchInLine + needle.length, to),
    leadingEllipsis: from > 0,
    trailingEllipsis: to < line.length,
  };
}

/** Formats `took_ms` like the design ("0.04 s"). */
export function formatTook(tookMs: number): string {
  return `${(Math.max(0, tookMs) / 1000).toFixed(2)} s`;
}

/** The line above the results: "1 result across 1 storage area", "12 results across 2 areas". */
export function resultSummary(total: number, storageAreas: number): string {
  const results = `${total} ${total === 1 ? "result" : "results"}`;
  if (total === 0) {
    return results;
  }
  return `${results} across ${storageAreas} storage ${
    storageAreas === 1 ? "area" : "areas"
  }`;
}

/**
 * The `root_ids` value for a set of selected storage areas.
 *
 * `null` means every storage area; an empty array means the user deselected all of them and the
 * page must not search at all.
 */
export function rootIdsForSelection(
  selected: readonly string[],
  all: readonly string[],
): readonly string[] | null {
  if (selected.length === all.length) {
    return null;
  }
  return selected;
}
