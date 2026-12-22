import { showHidden } from "../lib/visibleText";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import {
  FileQuestion,
  Folder,
  Search as SearchIcon,
} from "lucide-react";
import type { SearchHitDto } from "../generated/protocol";
import { useWorkspace } from "../app/workspace";
import { useSearch, type SearchQuery } from "../data/useSearch";
import { formatBytes } from "../lib/fileList";
import { fileTypeInfo, formatModified } from "../lib/fileRows";
import { nexusCall } from "../lib/nexus";
import {
  formatTook,
  highlightParts,
  hitKey,
  resultSummary,
  rootIdsForSelection,
  snippetFor,
  typeGroupCounts,
  type ModifiedRange,
  type SearchHit,
  type SearchMode,
  type SizeRange,
  type SnippetParts,
  type TypeGroup,
} from "../lib/search";
import { CheckMark } from "../components/CheckMark";
import { FileIcon } from "../components/FileIcon";
import { fileTypeTextClass, splitFileName } from "../lib/fileList";

/** A search request that the shell hands to the page (Ctrl+K, toolbar field, tag click). */
export interface SearchSeed {
  readonly query: string;
  readonly tagIds: readonly string[];
  /** Optional human-readable tag name shown above the results. */
  readonly tagLabel?: string;
  /** Changes on every shell request so the page focuses and applies the seed. */
  readonly nonce: number;
}

interface SearchPageProps {
  readonly seed: SearchSeed;
  readonly onOpenHit: (hit: SearchHit) => void;
}

const MODES: readonly { readonly id: SearchMode; readonly label: string }[] = [
  { id: "both", label: "Name + content" },
  { id: "name", label: "Name" },
  { id: "content", label: "Content" },
];

/** Token colour of the dot in front of each type group (`color.filetype.*`). */
const TYPE_GROUP_TONE: Readonly<Record<string, string>> = {
  documents: "bg-filetype-document",
  pdf: "bg-filetype-pdf",
  images: "bg-filetype-image",
  code: "bg-filetype-code",
  spreadsheets: "bg-filetype-spreadsheet",
  archives: "bg-filetype-archive",
  audio: "bg-filetype-audio",
  video: "bg-filetype-video",
  other: "bg-text-subtle",
};

const MODIFIED: readonly {
  readonly id: ModifiedRange;
  readonly label: string;
}[] = [
  { id: "any", label: "Any time" },
  { id: "today", label: "Today" },
  { id: "week", label: "Past 7 days" },
  { id: "month", label: "Past 30 days" },
];

const SIZES: readonly { readonly id: SizeRange; readonly label: string }[] = [
  { id: "any", label: "Any size" },
  { id: "small", label: "Under 1 MB" },
  { id: "medium", label: "1–10 MB" },
  { id: "large", label: "Over 10 MB" },
];

/** Maximum bytes the page reads for one context line (S4-06). */
const SNIPPET_BYTES = 64 * 1024;
/** At most this many snippet reads run at the same time (S4-06). */
const MAX_CONCURRENT_READS = 20;

/** Cached context lines; the oldest entries are dropped beyond this size. */
const SNIPPET_CACHE_LIMIT = 500;
const snippetCache = new Map<string, Promise<SnippetParts | null>>();
let activeReads = 0;
const readQueue: (() => void)[] = [];

function withReadSlot<T>(task: () => Promise<T>): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const run = () => {
      activeReads += 1;
      task()
        .then(resolve, reject)
        .finally(() => {
          activeReads -= 1;
          readQueue.shift()?.();
        });
    };
    if (activeReads < MAX_CONCURRENT_READS) {
      run();
    } else {
      readQueue.push(run);
    }
  });
}

function loadSnippet(
  hit: SearchHit,
  query: string,
): Promise<SnippetParts | null> {
  // The change time is part of the key, so an edited file is read again.
  const key = `${hitKey(hit)}\u0000${hit.modified_at}\u0000${query}`;
  const cached = snippetCache.get(key);
  if (cached !== undefined) {
    return cached;
  }
  const promise = withReadSlot(async () => {
    try {
      const result = await nexusCall({
        method: "files.read",
        params: {
          target: { root_id: hit.root_id, rel_path: hit.rel_path },
          offset: 0,
          max_bytes: SNIPPET_BYTES,
          encoding: "utf8",
        },
      });
      if (result.encoding === "base64") {
        return null;
      }
      return snippetFor(result.content, query);
    } catch {
      return null;
    }
  });
  snippetCache.set(key, promise);
  if (snippetCache.size > SNIPPET_CACHE_LIMIT) {
    const oldest = snippetCache.keys().next().value;
    if (oldest !== undefined) {
      snippetCache.delete(oldest);
    }
  }
  return promise;
}

/** Search page with real `search.files`/`search.content` results (UI_SPEC.md 4.3). */
export function SearchPage({ seed, onOpenHit }: SearchPageProps) {
  const { roots, rootsLoading, rootsError } = useWorkspace();
  const [text, setText] = useState(seed.query);
  const [mode, setMode] = useState<SearchMode>("both");
  const [tagIds, setTagIds] = useState<readonly string[]>(seed.tagIds);
  const [tagLabel, setTagLabel] = useState<string | undefined>(seed.tagLabel);
  const [extensions, setExtensions] = useState<readonly string[]>([]);
  const [modified, setModified] = useState<ModifiedRange>("any");
  const [size, setSize] = useState<SizeRange>("any");
  const [deselectedRoots, setDeselectedRoots] = useState<readonly string[]>([]);
  const inputRef = useRef<HTMLInputElement>(null);

  // A shell request (Ctrl+K, toolbar field, tag click) replaces the query and focuses the field.
  useEffect(() => {
    setText(seed.query);
    setTagIds(seed.tagIds);
    setTagLabel(seed.tagLabel);
    setExtensions([]);
    setMode("both");
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [seed.nonce, seed.query, seed.tagIds, seed.tagLabel]);

  const selectedRoots = useMemo(
    () =>
      roots
        .map((root) => root.root_id)
        .filter((rootId) => !deselectedRoots.includes(rootId)),
    [deselectedRoots, roots],
  );
  const rootIds =
    roots.length === 0
      ? []
      : rootIdsForSelection(
          selectedRoots,
          roots.map((root) => root.root_id),
        );

  const query: SearchQuery = useMemo(
    () => ({ text, mode, tagIds, ext: extensions, modified, size, rootIds }),
    [extensions, mode, modified, rootIds, size, tagIds, text],
  );
  const state = useSearch(query);
  const groups = useMemo(
    () => typeGroupCounts(state.typeCounts),
    [state.typeCounts],
  );
  const noRootSelected = roots.length > 0 && selectedRoots.length === 0;
  const storageAreasWithHits = useMemo(
    () => new Set(state.items.map((hit) => hit.root_id)).size,
    [state.items],
  );

  /**
   * Without a restriction every type is ticked. The first click narrows the results to that type,
   * further clicks add or remove types; removing the last one shows all types again.
   */
  function toggleGroup(group: TypeGroup) {
    if (group.extensions.length === 0) {
      // "Other" has no extensions to filter by, so it only leads back to all types.
      setExtensions([]);
      return;
    }
    const allSelected = group.extensions.every((extension) =>
      extensions.includes(extension),
    );
    const next = allSelected
      ? extensions.filter((extension) => !group.extensions.includes(extension))
      : [...new Set([...extensions, ...group.extensions])];
    setExtensions(next);
  }

  function toggleRoot(rootId: string) {
    setDeselectedRoots((current) =>
      current.includes(rootId)
        ? current.filter((id) => id !== rootId)
        : [...current, rootId],
    );
  }

  const rootById = useMemo(
    () => new Map(roots.map((root) => [root.root_id, root])),
    [roots],
  );

  return (
    <div className="flex min-h-0 flex-1">
      <h1 className="sr-only">Search</h1>
      <aside
        aria-label="Search filters"
        className="flex w-[232px] flex-none flex-col gap-4 overflow-y-auto border-r border-border-subtle px-4 py-[22px]"
      >
        <FilterSection title="Type">
          {groups.map(({ group, count }) => (
            <FilterCheckbox
              key={group.id}
              label={group.label}
              count={count}
              tone={TYPE_GROUP_TONE[group.id]}
              checked={
                extensions.length === 0 ||
                (group.extensions.length > 0 &&
                  group.extensions.every((extension) => extensions.includes(extension)))
              }
              onChange={() => toggleGroup(group)}
            />
          ))}
        </FilterSection>

        <FilterSection title="Modified">
          {MODIFIED.map((option) => (
            <RadioRow
              key={option.id}
              label={option.label}
              checked={modified === option.id}
              onChange={() => setModified(option.id)}
            />
          ))}
        </FilterSection>

        <FilterSection title="Size">
          {SIZES.map((option) => (
            <RadioRow
              key={option.id}
              label={option.label}
              checked={size === option.id}
              onChange={() => setSize(option.id)}
            />
          ))}
        </FilterSection>

        <FilterSection title="Storage">
          {roots.map((root) => (
            <FilterCheckbox
              key={root.root_id}
              label={root.display_name}
              checked={!deselectedRoots.includes(root.root_id)}
              onChange={() => toggleRoot(root.root_id)}
            />
          ))}
          {rootsLoading && roots.length === 0 ? (
            <span className="px-1 text-sm text-text-placeholder">
              Loading storage…
            </span>
          ) : null}
          {!rootsLoading && roots.length === 0 ? (
            <span className="px-1 text-sm text-text-placeholder">
              No storage areas yet.
            </span>
          ) : null}
        </FilterSection>
      </aside>

      <div className="min-w-0 flex-1 overflow-y-auto px-7 pb-8 pt-[22px]">
        <div className="flex h-12 items-center gap-2.5 rounded-xl border-[1.5px] border-border-strong bg-surface-input pl-4 pr-2 focus-within:border-focus-ring focus-within:shadow-[0_0_0_4px_var(--nx-color-accent-tint)]">
          <SearchIcon
            size={18}
            strokeWidth={1.75}
            aria-hidden="true"
            className="flex-none text-text-muted"
          />
          <input
            ref={inputRef}
            type="search"
            aria-label="Search query"
            placeholder="Search files and content…"
            value={text}
            onChange={(event) => setText(event.target.value)}
            className="min-w-0 flex-1 border-0 bg-transparent p-0 text-[15px] text-text-primary outline-none placeholder:text-text-placeholder focus-visible:outline-none"
          />
          <div
            role="group"
            aria-label="Search mode"
            className="flex flex-none items-center gap-0.5 rounded-lg border border-border-default bg-surface-code p-[3px]"
          >
            {MODES.map((item) => (
              <button
                key={item.id}
                type="button"
                aria-pressed={mode === item.id}
                onClick={() => setMode(item.id)}
                className={`h-7 rounded-sm px-3 text-md ${
                  mode === item.id
                    ? "bg-surface-hover-strong text-text-primary"
                    : "text-text-faint hover:text-text-secondary"
                }`}
              >
                {item.label}
              </button>
            ))}
          </div>
        </div>

        {tagIds.length > 0 ? (
          <div className="mt-3 flex items-center gap-2">
            <span className="rounded-md border border-border-default bg-surface-input px-2 py-1 text-sm text-text-secondary">
              {`Tag: ${tagLabel ?? tagIds.join(", ")}`}
            </span>
            <button
              type="button"
              onClick={() => {
                setTagIds([]);
                setTagLabel(undefined);
              }}
              className="text-sm text-text-faint hover:text-text-primary"
            >
              Clear tag
            </button>
          </div>
        ) : null}

        <div className="mb-2.5 mt-[18px] flex items-baseline gap-2">
          <span className="text-base text-text-subtle">
            {noRootSelected
              ? "Select at least one storage area."
              : state.searched
                ? `${resultSummary(state.total, storageAreasWithHits)} · ${formatTook(state.tookMs)}`
                : "Search all storage areas by name and content."}
          </span>
          {state.totalCapped ? (
            <span className="text-sm text-text-faint">
              Results cover the first 10,000 matches.
            </span>
          ) : null}
          {state.typeCountsCapped ? (
            <span className="text-sm text-text-faint">
              Counts cover the first 10,000 results.
            </span>
          ) : null}
          <span className="flex-1" />
          {state.searched ? (
            <span className="text-base text-text-subtle">
              Sorted by relevance
            </span>
          ) : null}
        </div>

        {rootsError !== null ? <StateNote text={rootsError} /> : null}
        {noRootSelected ? (
          <StateNote text="Every storage area is deselected." />
        ) : null}
        {!state.searched && roots.length > 0 ? (
          <StateNote text="Type a word to find files by name or content." />
        ) : null}
        {state.loading && state.items.length === 0 ? (
          <StateNote text="Searching…" />
        ) : null}
        {state.error !== null ? <StateNote text={state.error} /> : null}

        {!state.loading &&
        state.searched &&
        state.error === null &&
        state.items.length === 0 &&
        !noRootSelected ? (
          <StateNote
            text={
              tagIds.length > 0 && text.trim().length === 0
                ? "No files carry this tag yet."
                : `No results for “${text.trim()}”.`
            }
          />
        ) : null}

        {state.items.length > 0 ? (
          <div
            role="list"
            aria-label="Search results"
            className="flex flex-col gap-2"
          >
            {state.items.map((hit) => (
              <SearchResultRow
                key={hitKey(hit)}
                hit={hit}
                query={text}
                path={pathFor(hit, rootById)}
                onOpen={() => onOpenHit(hit)}
              />
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

function pathFor(
  hit: SearchHitDto,
  roots: ReadonlyMap<
    string,
    { readonly path: string; readonly display_name: string }
  >,
): string {
  const root = roots.get(hit.root_id);
  const base = root?.path ?? root?.display_name ?? hit.root_id;
  const cut = hit.rel_path.lastIndexOf("\\");
  const folder = cut < 0 ? base : `${base}\\${hit.rel_path.slice(0, cut)}`;
  const storage = root?.display_name ?? hit.root_id;
  // The reference shows the folder followed by the storage area ("… · Projects (D:)").
  return `${folder} · ${storage}`;
}

function SearchResultRow({
  hit,
  query,
  path,
  onOpen,
}: {
  hit: SearchHit;
  query: string;
  path: string;
  onOpen: () => void;
}) {
  const type = hit.kind === "folder" ? null : fileTypeInfo(hit.name);
  const { base, extension } = splitFileName(hit.name);
  const sizeLabel =
    hit.size === null || hit.size === undefined ? "—" : formatBytes(hit.size);

  return (
    <button
      type="button"
      title={showHidden(hit.name)}
      onClick={onOpen}
      className="flex w-full items-start gap-3.5 rounded-xl border border-border-default bg-surface-card px-4 py-3.5 text-left hover:border-border-strong hover:bg-surface-hover"
    >
      {type === null ? (
        <Folder
          size={30}
          strokeWidth={1.5}
          aria-hidden="true"
          className="flex-none text-folder-grey-tab brightness-200"
        />
      ) : (
        <FileIcon icon={type.icon} size={30} />
      )}
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2">
          <span className="truncate text-[13.5px] text-text-secondary">
            <Highlighted text={type === null ? showHidden(hit.name) : base} query={query} />
            {type === null ? null : (
              <span className={fileTypeTextClass[type.kind]}>
                <Highlighted text={extension} query={query} />
              </span>
            )}
          </span>
          {hit.nameMatch ? <Badge label="Name" /> : null}
          {hit.contentMatch ? <Badge label="Content" /> : null}
        </span>
        <span className="mt-[3px] block truncate text-sm text-text-placeholder">{path}</span>
        {hit.contentMatch ? <ContentSnippet hit={hit} query={query} /> : null}
      </span>
      <span className="flex flex-none flex-col items-end text-md leading-[1.6] text-text-subtle">
        <span>{formatModified(hit.modified_at)}</span>
        <span>{sizeLabel}</span>
      </span>
    </button>
  );
}

export function ContentSnippet({
  hit,
  query,
}: {
  hit: SearchHit;
  query: string;
}) {
  const ref = useRef<HTMLSpanElement>(null);
  const [snippet, setSnippet] = useState<SnippetParts | null | undefined>(
    undefined,
  );

  useEffect(() => {
    setSnippet(undefined);
    if (typeof IntersectionObserver === "undefined") {
      void loadSnippet(hit, query).then(setSnippet);
      return;
    }
    const element = ref.current;
    if (element === null) {
      return;
    }
    let active = true;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        observer.disconnect();
        void loadSnippet(hit, query).then((parts) => {
          if (active) {
            setSnippet(parts);
          }
        });
      }
    });
    observer.observe(element);
    return () => {
      active = false;
      observer.disconnect();
    };
  }, [hit, query]);

  // Without a match in the first 64 KiB the card shows no context line (S4-06).
  if (snippet === null) {
    return null;
  }

  return (
    <span
      ref={ref}
      data-snippet={hit.rel_path}
      className="mt-2 block min-w-0 truncate rounded-md border border-border-subtle bg-surface-code px-2.5 py-2 text-md text-text-muted"
    >
      {snippet === undefined ? null : (
        <>
          {snippet.leadingEllipsis ? "…" : ""}
          {snippet.before}
          <mark className="rounded-2xs bg-surface-highlight font-semibold text-text-strong">
            {snippet.match}
          </mark>
          {snippet.after}
          {snippet.trailingEllipsis ? "…" : ""}
        </>
      )}
    </span>
  );
}

function Highlighted({ text, query }: { text: string; query: string }) {
  return (
    <>
      {highlightParts(text, query).map((part, index) =>
        part.match ? (
          <mark
            key={index}
            className="rounded-2xs bg-surface-highlight font-semibold text-text-strong"
          >
            {part.text}
          </mark>
        ) : (
          <span key={index}>{part.text}</span>
        ),
      )}
    </>
  );
}

function Badge({ label }: { label: string }) {
  return (
    <span className="flex h-5 flex-none items-center rounded-[6px] bg-surface-badge px-[7px] text-xs text-text-muted">
      {label}
    </span>
  );
}

function FilterSection({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <section aria-label={title} className="flex flex-col border-b border-border-subtle pb-4 last:border-b-0 last:pb-0">
      <h2 className="m-0 mb-2 text-md font-medium text-text-placeholder">
        {title}
      </h2>
      {children}
    </section>
  );
}

function FilterCheckbox({
  label,
  count,
  tone,
  checked,
  onChange,
}: {
  label: string;
  count?: number;
  tone?: string;
  checked: boolean;
  onChange: () => void;
}) {
  return (
    <label className="relative flex h-8 cursor-pointer items-center gap-2.5 rounded-md px-2 text-body text-text-secondary hover:bg-surface-hover">
      <input
        type="checkbox"
        checked={checked}
        onChange={onChange}
        className="sr-only"
      />
      <CheckMark state={checked ? "on" : "off"} />
      {tone === undefined ? null : (
        <span aria-hidden="true" className={`h-2 w-2 flex-none rounded-2xs ${tone}`} />
      )}
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {count === undefined ? null : (
        <span className="text-sm tabular-nums text-text-placeholder">{count}</span>
      )}
    </label>
  );
}

function RadioRow({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: () => void;
}) {
  return (
    <label className="relative flex h-8 cursor-pointer items-center gap-2.5 rounded-md px-2 text-body text-text-secondary hover:bg-surface-hover">
      <input
        type="radio"
        checked={checked}
        onChange={onChange}
        className="sr-only"
      />
      <span
        aria-hidden="true"
        className={`flex h-4 w-4 flex-none items-center justify-center rounded-full border-[1.5px] ${
          checked ? "border-text-primary" : "border-border-checkbox"
        }`}
      >
        {checked ? (
          <span className="h-1.5 w-1.5 rounded-full bg-text-primary" />
        ) : null}
      </span>
      <span className="min-w-0 flex-1 truncate">{label}</span>
    </label>
  );
}

function StateNote({ text }: { text: string }) {
  return (
    <div className="flex items-center gap-2.5 rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-5 text-base text-text-placeholder">
      <FileQuestion
        size={18}
        strokeWidth={1.75}
        aria-hidden="true"
        className="flex-none"
      />
      <span>{text}</span>
    </div>
  );
}
