import { useEffect, useRef, useState } from "react";
import type { SearchFilter } from "../generated/protocol";
import { describeError } from "../lib/errors";
import { nexusCall } from "../lib/nexus";
import {
  mergeSearchHits,
  mergeTypeCounts,
  type ModifiedRange,
  type SearchHit,
  type SearchMode,
  type SizeRange,
} from "../lib/search";

/** Wait after the last keystroke before the search starts (UI_SPEC.md 4.3). */
export const SEARCH_DEBOUNCE_MS = 200;
/** Page size sent to the core (1 to 1000). */
const SEARCH_LIMIT = 200;
const DAY_MS = 24 * 60 * 60 * 1000;
const MIB = 1024 * 1024;

/** Everything one search needs. */
export interface SearchQuery {
  readonly text: string;
  readonly mode: SearchMode;
  readonly tagIds: readonly string[];
  readonly ext: readonly string[];
  readonly modified: ModifiedRange;
  readonly size: SizeRange;
  /** `null` searches every storage area, an empty array means none is selected. */
  readonly rootIds: readonly string[] | null;
}

/** State of the Search page. */
export interface SearchState {
  readonly items: readonly SearchHit[];
  readonly typeCounts: Readonly<Record<string, number>>;
  readonly typeCountsCapped: boolean;
  readonly total: number;
  readonly totalCapped: boolean;
  readonly tookMs: number;
  readonly indexFreshAt: number | null;
  readonly loading: boolean;
  readonly searched: boolean;
  readonly error: string | null;
}

const EMPTY: SearchState = {
  items: [],
  typeCounts: {},
  typeCountsCapped: false,
  total: 0,
  totalCapped: false,
  tookMs: 0,
  indexFreshAt: null,
  loading: false,
  searched: false,
  error: null,
};

/** Lower bound of the Modified filter; "Today" starts at local midnight. */
export function modifiedAfter(
  range: ModifiedRange,
  now: Date = new Date(),
): number | null {
  const nowMs = now.getTime();
  switch (range) {
    case "today":
      return new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate(),
      ).getTime();
    case "week":
      return nowMs - 7 * DAY_MS;
    case "month":
      return nowMs - 30 * DAY_MS;
    case "any":
    default:
      return null;
  }
}

function filterFor(query: SearchQuery): SearchFilter {
  const filter: SearchFilter = {};
  if (query.ext.length > 0) {
    filter.ext = [...query.ext];
  }
  if (query.tagIds.length > 0) {
    filter.tag_ids = [...query.tagIds];
  }
  const after = modifiedAfter(query.modified);
  if (after !== null) {
    filter.modified_after = after;
  }
  if (query.size === "small") {
    filter.max_size = MIB;
  } else if (query.size === "medium") {
    filter.min_size = MIB;
    filter.max_size = 10 * MIB;
  } else if (query.size === "large") {
    filter.min_size = 10 * MIB;
  }
  return filter;
}

function mergeResult(
  name: Awaited<ReturnType<typeof searchNames>> | null,
  content: Awaited<ReturnType<typeof searchContents>> | null,
): Omit<SearchState, "loading" | "searched" | "error"> {
  const primary = name ?? content;
  const typeCounts =
    name !== null && content !== null
      ? mergeTypeCounts(name.type_counts, content.type_counts)
      : (primary?.type_counts ?? {});
  return {
    items: mergeSearchHits(name?.items ?? [], content?.items ?? []),
    typeCounts,
    typeCountsCapped: primary?.type_counts_capped ?? false,
    // The two methods can count the same entry. Their totals cannot be added up reliably, so the
    // larger one is shown, consistent with `mergeTypeCounts`.
    total: Math.max(name?.total ?? 0, content?.total ?? 0),
    totalCapped: name?.total_capped === true || content?.total_capped === true,
    tookMs: Math.max(name?.took_ms ?? 0, content?.took_ms ?? 0),
    indexFreshAt: primary?.index_fresh_at ?? null,
  };
}

function searchNames(query: SearchQuery, filter: SearchFilter) {
  const text = query.text.trim();
  return nexusCall({
    method: "search.files",
    params: {
      query: text,
      root_ids: query.rootIds === null ? undefined : [...query.rootIds],
      filter,
      sort: "relevance",
      limit: SEARCH_LIMIT,
    },
  });
}

function searchContents(query: SearchQuery, filter: SearchFilter) {
  const text = query.text.trim();
  return nexusCall({
    method: "search.content",
    params: {
      query: text,
      root_ids: query.rootIds === null ? undefined : [...query.rootIds],
      filter,
      limit: SEARCH_LIMIT,
    },
  });
}

/**
 * Runs the debounced search and discards answers that belong to an older query or filter.
 *
 * `both` queries `search.files` and `search.content` in parallel. A failing half does not throw
 * away the other half; the page reports an error only when both fail.
 */
export function useSearch(query: SearchQuery): SearchState {
  const [state, setState] = useState<SearchState>(EMPTY);
  const request = useRef(0);
  const key = JSON.stringify(query);

  useEffect(() => {
    const requestId = request.current + 1;
    request.current = requestId;

    const text = query.text.trim();
    const active =
      (text.length > 0 || query.tagIds.length > 0) &&
      (query.rootIds === null || query.rootIds.length > 0);

    if (!active) {
      setState(EMPTY);
      return;
    }

    setState((current) => ({
      ...current,
      loading: true,
      searched: true,
      error: null,
    }));

    const filter = filterFor(query);
    const timer = setTimeout(() => {
      const wantNames = query.mode !== "content";
      const wantContent = query.mode !== "name";
      const namePromise = wantNames
        ? searchNames(query, filter)
        : Promise.resolve(null);
      const contentPromise = wantContent
        ? searchContents(query, filter)
        : Promise.resolve(null);

      void Promise.allSettled([namePromise, contentPromise]).then(
        ([nameResult, contentResult]) => {
          if (request.current !== requestId) {
            return;
          }
          const name =
            nameResult.status === "fulfilled" ? nameResult.value : null;
          const content =
            contentResult.status === "fulfilled" ? contentResult.value : null;

          if (name === null && content === null) {
            const reason =
              nameResult.status === "rejected"
                ? nameResult.reason
                : contentResult.status === "rejected"
                  ? contentResult.reason
                  : null;
            setState({
              ...EMPTY,
              searched: true,
              error: describeError(reason ?? new Error("The search failed.")),
            });
            return;
          }

          setState({
            ...mergeResult(name, content),
            loading: false,
            searched: true,
            error: null,
          });
        },
      );
    }, SEARCH_DEBOUNCE_MS);

    return () => clearTimeout(timer);
  }, [key]);

  return state;
}
