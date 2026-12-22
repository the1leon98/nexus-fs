import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import type {
  AiContextFileRef,
  FileSort,
  RootDto,
  SortOrder,
} from "../generated/protocol";
import { useFolder, type FolderState } from "../data/useFolder";
import { useRoots } from "../data/useRoots";
import { pickFolder } from "../lib/pickFolder";
import { describeError, describeRootAddError } from "../lib/errors";

export interface WorkspaceLocation {
  readonly rootId: string;
  readonly relPath: string;
}

export interface BreadcrumbSegment {
  readonly label: string;
  readonly relPath: string;
  readonly current: boolean;
}

export interface SelectionSummary {
  readonly count: number;
  /** `null` when the whole folder is selected and its size is not known without loading it. */
  readonly sizeBytes: number | null;
}

/** A file that the Explorer should select after opening its folder (search, later shortcuts). */
export interface RevealTarget {
  readonly rootId: string;
  readonly relPath: string;
}

export interface WorkspaceValue {
  readonly roots: readonly RootDto[];
  readonly rootsLoading: boolean;
  readonly rootsError: string | null;
  readonly currentRoot: RootDto | null;
  readonly relPath: string;
  readonly currentFolderName: string;
  readonly breadcrumb: readonly BreadcrumbSegment[];
  readonly listing: FolderState;
  readonly sort: FileSort;
  readonly order: SortOrder;
  readonly setSort: (sort: FileSort, order: SortOrder) => void;
  readonly openRoot: (rootId: string) => void;
  readonly openFolder: (rootId: string, relPath: string) => void;
  readonly openBreadcrumb: (index: number) => void;
  readonly reloadRoots: () => void;
  readonly addRootFromDialog: () => Promise<void>;
  readonly createManagedFolder: () => Promise<void>;
  /** Whether the dialog with the Windows folders is open. */
  readonly addFoldersOpen: boolean;
  readonly setAddFoldersOpen: (open: boolean) => void;
  /** Adds several folders and returns a readable error for each path that was refused. */
  readonly addFolders: (paths: readonly string[]) => Promise<ReadonlyMap<string, string>>;
  /** Resolves to `true` when the storage area was taken out of NEXUS. */
  readonly removeStorageArea: (rootId: string) => Promise<boolean>;
  readonly goBack: () => void;
  readonly goForward: () => void;
  readonly canGoBack: boolean;
  readonly canGoForward: boolean;
  readonly selection: SelectionSummary;
  readonly setSelection: (selection: SelectionSummary) => void;
  readonly reveal: RevealTarget | null;
  readonly revealFile: (rootId: string, relPath: string) => void;
  readonly clearReveal: () => void;
  readonly actionError: string | null;
  readonly clearActionError: () => void;
  /** Files the human picked for the AI Workspace context. */
  readonly aiContextFiles: readonly AiContextFileRef[];
  readonly addAiContextFiles: (files: readonly AiContextFileRef[]) => void;
  readonly removeAiContextFile: (file: AiContextFileRef) => void;
}

interface HistoryState {
  readonly entries: readonly WorkspaceLocation[];
  readonly index: number;
}

const EMPTY_SELECTION: SelectionSummary = { count: 0, sizeBytes: 0 };

const WorkspaceContext = createContext<WorkspaceValue | null>(null);

function joinRelative(base: string, name: string): string {
  return base.length === 0 ? name : `${base}\\${name}`;
}

/**
 * Real storage and folder state shared by sidebar, toolbar, Explorer and status bar (S2-08).
 *
 * It wraps the `roots.list` and `files.list` hooks and keeps the folder history, sorting and
 * selection summary in one place. Only names shown to the user are derived here; all file access
 * still goes through `nexus_call`.
 */
export function WorkspaceProvider({ children }: { readonly children: ReactNode }) {
  const { roots, loading: rootsLoading, error: rootsError, reload: reloadRoots, addRoot, createManaged, removeRoot } = useRoots();
  const [history, setHistory] = useState<HistoryState>({ entries: [], index: -1 });
  const [sort, setSortState] = useState<FileSort>("name");
  const [order, setOrderState] = useState<SortOrder>("asc");
  const [selection, setSelection] = useState<SelectionSummary>(EMPTY_SELECTION);
  const [reveal, setReveal] = useState<RevealTarget | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [addFoldersOpen, setAddFoldersOpen] = useState(false);
  const [aiContextFiles, setAiContextFiles] = useState<readonly AiContextFileRef[]>([]);

  const location = history.entries[history.index] ?? null;
  const currentRoot = useMemo(
    () => roots.find((root) => root.root_id === location?.rootId) ?? null,
    [location?.rootId, roots],
  );
  const relPath = location?.relPath ?? "";
  const listing = useFolder(currentRoot?.root_id ?? null, relPath, sort, order);

  // Select the first root after startup and drop a location whose root disappeared.
  useEffect(() => {
    if (roots.length === 0) {
      if (history.entries.length > 0) {
        setHistory({ entries: [], index: -1 });
      }
      return;
    }
    if (location === null || !roots.some((root) => root.root_id === location.rootId)) {
      const first = { rootId: roots[0]!.root_id, relPath: "" };
      setHistory({ entries: [first], index: 0 });
    }
  }, [history.entries.length, location, roots]);

  const openFolder = useCallback((rootId: string, nextRelPath: string) => {
    const next: WorkspaceLocation = { rootId, relPath: nextRelPath };
    setHistory((current) => {
      const active = current.entries[current.index];
      if (active && active.rootId === next.rootId && active.relPath === next.relPath) {
        return current;
      }
      const entries = [...current.entries.slice(0, current.index + 1), next];
      return { entries, index: entries.length - 1 };
    });
    setSelection(EMPTY_SELECTION);
    setActionError(null);
  }, []);

  const openRoot = useCallback(
    (rootId: string) => {
      openFolder(rootId, "");
    },
    [openFolder],
  );

  /**
   * Opens the folder that contains a file and remembers the file to select once the listing is
   * there; the Explorer applies and clears the target.
   */
  const revealFile = useCallback(
    (rootId: string, relPath: string) => {
      const cut = relPath.lastIndexOf("\\");
      const parent = cut < 0 ? "" : relPath.slice(0, cut);
      setReveal({ rootId, relPath });
      openFolder(rootId, parent);
    },
    [openFolder],
  );

  const clearReveal = useCallback(() => setReveal(null), []);

  const addAiContextFiles = useCallback((files: readonly AiContextFileRef[]) => {
    setAiContextFiles((current) => {
      const merged = [...current];
      for (const file of files) {
        if (
          !merged.some(
            (entry) =>
              entry.root_id === file.root_id && entry.path === file.path,
          )
        ) {
          merged.push(file);
        }
      }
      return merged;
    });
  }, []);

  const removeAiContextFile = useCallback((file: AiContextFileRef) => {
    setAiContextFiles((current) =>
      current.filter(
        (entry) => entry.root_id !== file.root_id || entry.path !== file.path,
      ),
    );
  }, []);

  const goBack = useCallback(() => {
    setHistory((current) =>
      current.index > 0 ? { ...current, index: current.index - 1 } : current,
    );
    setSelection(EMPTY_SELECTION);
  }, []);

  const goForward = useCallback(() => {
    setHistory((current) =>
      current.index < current.entries.length - 1
        ? { ...current, index: current.index + 1 }
        : current,
    );
    setSelection(EMPTY_SELECTION);
  }, []);

  const setSort = useCallback((nextSort: FileSort, nextOrder: SortOrder) => {
    setSortState(nextSort);
    setOrderState(nextOrder);
    setSelection(EMPTY_SELECTION);
  }, []);

  const addRootFromDialog = useCallback(async () => {
    try {
      const path = await pickFolder();
      if (path === null) {
        return;
      }
      const root = await addRoot(path);
      openRoot(root.root_id);
    } catch (reason) {
      setActionError(describeRootAddError(reason));
    }
  }, [addRoot, openRoot]);

  const createManagedFolder = useCallback(async () => {
    try {
      const root = await createManaged();
      openRoot(root.root_id);
    } catch (reason) {
      setActionError(describeRootAddError(reason));
    }
  }, [createManaged, openRoot]);

  const addFolders = useCallback(
    async (paths: readonly string[]) => {
      const errors = new Map<string, string>();
      let first: string | null = null;
      // One after the other: the core checks each folder against those added before.
      for (const path of paths) {
        try {
          const root = await addRoot(path);
          first ??= root.root_id;
        } catch (reason) {
          errors.set(path, describeRootAddError(reason));
        }
      }
      if (first !== null) {
        openRoot(first);
      }
      return errors;
    },
    [addRoot, openRoot],
  );

  const removeStorageArea = useCallback(
    async (rootId: string) => {
      try {
        await removeRoot(rootId);
      } catch (reason) {
        setActionError(describeError(reason));
        return false;
      }
      // Back and Forward must not lead into the removed area.
      setHistory((current) => {
        const entries = current.entries.filter((entry) => entry.rootId !== rootId);
        const before = current.entries
          .slice(0, current.index + 1)
          .filter((entry) => entry.rootId !== rootId).length;
        return { entries, index: entries.length === 0 ? -1 : Math.max(0, before - 1) };
      });
      setSelection(EMPTY_SELECTION);
      setAiContextFiles((current) => current.filter((file) => file.root_id !== rootId));
      setActionError(null);
      return true;
    },
    [removeRoot],
  );

  const breadcrumb = useMemo<readonly BreadcrumbSegment[]>(() => {
    if (currentRoot === null) {
      return [];
    }
    const segments: BreadcrumbSegment[] = [
      { label: currentRoot.display_name, relPath: "", current: relPath.length === 0 },
    ];
    const parts = relPath.length === 0 ? [] : relPath.split("\\").filter(Boolean);
    let prefix = "";
    parts.forEach((part, index) => {
      prefix = joinRelative(prefix, part);
      segments.push({
        label: part,
        relPath: prefix,
        current: index === parts.length - 1,
      });
    });
    return segments;
  }, [currentRoot, relPath]);

  const openBreadcrumb = useCallback(
    (index: number) => {
      const segment = breadcrumb[index];
      if (currentRoot !== null && segment !== undefined) {
        openFolder(currentRoot.root_id, segment.relPath);
      }
    },
    [breadcrumb, currentRoot, openFolder],
  );

  const currentFolderName =
    currentRoot === null
      ? "No storage area"
      : relPath.length === 0
        ? currentRoot.display_name
        : (relPath.split("\\").filter(Boolean).pop() ?? currentRoot.display_name);

  const value = useMemo<WorkspaceValue>(
    () => ({
      roots,
      rootsLoading,
      rootsError,
      currentRoot,
      relPath,
      currentFolderName,
      breadcrumb,
      listing,
      sort,
      order,
      setSort,
      openRoot,
      openFolder,
      openBreadcrumb,
      reloadRoots,
      addRootFromDialog,
      createManagedFolder,
      addFoldersOpen,
      setAddFoldersOpen,
      addFolders,
      removeStorageArea,
      goBack,
      goForward,
      canGoBack: history.index > 0,
      canGoForward: history.index >= 0 && history.index < history.entries.length - 1,
      selection,
      setSelection,
      reveal,
      revealFile,
      clearReveal,
      actionError,
      clearActionError: () => setActionError(null),
      aiContextFiles,
      addAiContextFiles,
      removeAiContextFile,
    }),
    [
      actionError,
      aiContextFiles,
      addAiContextFiles,
      addFolders,
      addFoldersOpen,
      addRootFromDialog,
      breadcrumb,
      clearReveal,
      createManagedFolder,
      currentFolderName,
      currentRoot,
      goBack,
      goForward,
      history.entries.length,
      history.index,
      listing,
      openBreadcrumb,
      openFolder,
      openRoot,
      order,
      relPath,
      reloadRoots,
      removeAiContextFile,
      removeStorageArea,
      reveal,
      revealFile,
      roots,
      rootsError,
      rootsLoading,
      selection,
      setSort,
      sort,
    ],
  );

  return <WorkspaceContext.Provider value={value}>{children}</WorkspaceContext.Provider>;
}

/** Reads the real workspace state; must be used below `WorkspaceProvider`. */
export function useWorkspace(): WorkspaceValue {
  const value = useContext(WorkspaceContext);
  if (value === null) {
    throw new Error("useWorkspace must be used inside WorkspaceProvider");
  }
  return value;
}
