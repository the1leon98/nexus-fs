import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode, UIEvent } from "react";
import { FolderPlus, LayoutGrid, List, Upload } from "lucide-react";
import type { FileEntry, FolderCardData, FolderColor } from "../demo/demoData";
import { useFileMetadata } from "../data/useFolder";
import { useWorkspace } from "../app/workspace";
import { useUiData } from "../app/uiData";
import { getPreferenceStorage } from "../app/sidebarState";
import { readViewPreference, writeViewPreference, type ExplorerView } from "../app/viewState";
import { nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";
import { toExplorerFile, type ExplorerFile } from "../lib/fileRows";
import { summaryKey, useFolderSummaries } from "../data/useFolderSummaries";
import { keepSelection, sameSelection } from "../lib/selection";
import { FileTable, type FileTableSortKey } from "../components/FileTable";
import { FileGrid } from "../components/FileGrid";
import { DetailsPanel } from "../components/DetailsPanel";
import { FolderCard } from "../components/FolderCard";
import { ContextMenu } from "../components/ContextMenu";
import { Toast } from "../components/Toast";

type ViewMode = ExplorerView;

interface ToastState {
  readonly message: string;
  readonly tone: "success" | "info";
  readonly actionLabel?: string;
  readonly onAction?: () => void;
}

interface MenuState {
  readonly kind: "file" | "folder";
  readonly x: number;
  readonly y: number;
  readonly file?: ExplorerFile;
  readonly folderId?: string;
}

interface ExplorerPageProps {
  readonly detailsOpen: boolean;
  readonly onCloseDetails: () => void;
  readonly onOpenDetails: () => void;
}

const NO_LABELS: readonly [string, string] = ["", ""];

/** Explorer with real folders and files from the core (UI_SPEC.md 4.2). */
export function ExplorerPage({ detailsOpen, onCloseDetails, onOpenDetails }: ExplorerPageProps) {
  const {
    roots,
    rootsLoading,
    rootsError,
    reloadRoots,
    currentRoot,
    relPath,
    currentFolderName,
    listing,
    sort,
    order,
    setSort,
    openFolder,
    addRootFromDialog,
    setSelection,
    reveal,
    clearReveal,
  } = useWorkspace();
  const ui = useUiData();

  const [view, setViewState] = useState<ViewMode>(() =>
    readViewPreference(getPreferenceStorage()),
  );
  const [selectedIds, setSelectedIds] = useState<readonly string[]>([]);
  const [anchorId, setAnchorId] = useState<string | null>(null);
  const [detailFileId, setDetailFileId] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [tagPickerOpen, setTagPickerOpen] = useState(false);
  const previousFiles = useRef<readonly ExplorerFile[]>([]);

  const files = useMemo<ExplorerFile[]>(
    () => listing.items.filter((entry) => entry.kind !== "folder").map((entry) => toExplorerFile(entry)),
    [listing.items],
  );
  const folders = useMemo(
    () => listing.items.filter((entry) => entry.kind === "folder"),
    [listing.items],
  );
  const folderTargets = useMemo(
    () =>
      currentRoot === null
        ? []
        : folders.map((folder) => ({
            rootId: currentRoot.root_id,
            relPath: folder.rel_path,
          })),
    [currentRoot, folders],
  );
  const folderSummaries = useFolderSummaries(folderTargets, ui.revision);
  const folderCards = useMemo<FolderCardData[]>(
    () =>
      folders.map((folder) => {
        const summary = currentRoot
          ? folderSummaries[summaryKey(currentRoot.root_id, folder.rel_path)]
          : undefined;
        const total = summary?.total ?? 0;
        return {
          id: folder.rel_path,
          name: folder.name,
          meta: `${total} ${total === 1 ? "entry" : "entries"}`,
          color: (summary?.color ?? folder.color ?? "grey") as FolderColor,
          labels: summary?.labels ?? NO_LABELS,
        };
      }),
    [currentRoot, folderSummaries, folders],
  );

  const detailFile = files.find((file) => file.id === detailFileId) ?? null;
  const metadata = useFileMetadata(
    currentRoot?.root_id ?? null,
    detailFile?.id ?? null,
    ui.revision,
  );
  const selectedFiles = useMemo(
    () => files.filter((file) => selectedIds.includes(file.id)),
    [files, selectedIds],
  );
  const selectedSizeBytes = selectedFiles.reduce((sum, file) => sum + file.sizeBytes, 0);
  const reloadListing = listing.reload;

  // A new folder or sort starts with a clean selection and status line.
  useEffect(() => {
    setSelectedIds([]);
    setAnchorId(null);
    setDetailFileId(null);
    setTagPickerOpen(false);
    setSelection({ count: 0, sizeBytes: 0 });
  }, [currentRoot?.root_id, relPath, sort, order, setSelection]);

  // A colour or tag change is written to the NEXUS database; the listing then shows the new state.
  useEffect(() => {
    if (ui.revision > 0) {
      reloadListing();
    }
  }, [reloadListing, ui.revision]);

  // A rename outside NEXUS changes the path but keeps the stable `uid`. Move the selection to the
  // new path instead of dropping it (S5-00).
  useEffect(() => {
    // A reload empties the listing for a moment; that is not a rename. Keep the previous rows so
    // the comparison after the reload still knows their `uid`.
    if (listing.loading) {
      return;
    }
    const previous = previousFiles.current;
    previousFiles.current = files;
    const remap = (id: string | null): string | null =>
      id === null ? null : (keepSelection(previous, files, [id])[0] ?? null);
    setSelectedIds((current) => {
      const next = keepSelection(previous, files, current);
      return sameSelection(current, next) ? current : next;
    });
    setAnchorId((current) => {
      const next = remap(current);
      return next === current ? current : next;
    });
    setDetailFileId((current) => {
      const next = remap(current);
      return next === current ? current : next;
    });
  }, [files, listing.loading]);

  useEffect(() => {
    setSelection({ count: selectedFiles.length, sizeBytes: selectedSizeBytes });
  }, [selectedFiles.length, selectedSizeBytes, setSelection]);

  // A search result (or a later shortcut) asks the Explorer to select one file after opening its folder.
  useEffect(() => {
    if (reveal === null || reveal.rootId !== currentRoot?.root_id) {
      return;
    }
    const match = files.find((file) => file.id === reveal.relPath);
    if (match === undefined) {
      return;
    }
    setSelectedIds([match.id]);
    setAnchorId(match.id);
    setDetailFileId(match.id);
    clearReveal();
  }, [clearReveal, currentRoot?.root_id, files, reveal]);

  useEffect(() => () => setSelection({ count: 0, sizeBytes: 0 }), [setSelection]);

  function handleSelection(ids: string[], anchor: string | null) {
    setSelectedIds(ids);
    setAnchorId(anchor);
    setDetailFileId(ids[ids.length - 1] ?? null);
  }

  function changeView(next: ViewMode) {
    setViewState(next);
    writeViewPreference(getPreferenceStorage(), next);
  }

  // Esc clears the selection unless a menu, the tag picker or a text field owns the key.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || menu !== null || tagPickerOpen) {
        return;
      }
      const target = event.target;
      if (
        target instanceof HTMLElement &&
        (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)
      ) {
        return;
      }
      setSelectedIds([]);
      setAnchorId(null);
      setDetailFileId(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [menu, tagPickerOpen]);

  function showUnavailable() {
    setToast({ message: "Available in a later version", tone: "info" });
  }

  function handleSort(key: FileTableSortKey, direction: "asc" | "desc") {
    setSort(key, direction);
  }

  async function handleFolderColor(folderId: string, color: FolderColor) {
    if (currentRoot === null) {
      return;
    }
    const previous = (folders.find((folder) => folder.rel_path === folderId)?.color ?? "grey") as FolderColor;
    const target = { root_id: currentRoot.root_id, rel_path: folderId };
    try {
      await ui.setAppearance(target, color);
      setToast({
        message: "Folder color updated",
        tone: "success",
        actionLabel: "Undo",
        onAction: () => {
          void ui.setAppearance(target, previous);
          setToast(null);
        },
      });
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
    }
  }

  async function handlePin(folderId: string) {
    if (currentRoot === null) {
      return;
    }
    const target = { root_id: currentRoot.root_id, rel_path: folderId };
    try {
      await ui.addPin(target, "both");
      setToast({
        message: "Pinned to Home and Favorites",
        tone: "success",
        actionLabel: "Undo",
        onAction: () => {
          void ui.removePin(target);
          setToast(null);
        },
      });
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
    }
  }

  function handleAddTag(file: ExplorerFile) {
    setSelectedIds([file.id]);
    setAnchorId(file.id);
    setDetailFileId(file.id);
    setTagPickerOpen(true);
    onOpenDetails();
  }

  function tagTarget() {
    if (currentRoot === null || detailFile === null) {
      throw new Error("Select a file in an indexed storage area first.");
    }
    return { root_id: currentRoot.root_id, rel_path: detailFile.id };
  }

  async function assignTag(tagId: string) {
    try {
      await ui.assignTag(tagId, [tagTarget()]);
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
      throw reason;
    }
  }

  async function createAndAssignTag(name: string) {
    try {
      const tag = await ui.createTag(name);
      await ui.assignTag(tag.tag_id, [tagTarget()]);
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
      throw reason;
    }
  }

  async function removeTag(tagId: string) {
    try {
      await ui.unassignTag(tagId, [tagTarget()]);
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
      throw reason;
    }
  }

  function openEntry(file: FileEntry) {
    if (currentRoot === null) {
      return;
    }
    const entry = files.find((candidate) => candidate.id === file.id);
    if (entry?.protocolKind === "folder") {
      openFolder(currentRoot.root_id, file.id);
      return;
    }
    void nexusCall({
      method: "files.open_external",
      params: { target: { root_id: currentRoot.root_id, rel_path: file.id } },
    }).catch((reason: unknown) => {
      setToast({ message: describeError(reason), tone: "info" });
    });
  }

  function handleScroll(event: UIEvent<HTMLDivElement>) {
    const element = event.currentTarget;
    if (
      listing.nextCursor !== null &&
      !listing.loading &&
      !listing.loadingMore &&
      element.scrollHeight - element.scrollTop - element.clientHeight < 320
    ) {
      listing.loadMore();
    }
  }

  if (rootsLoading && roots.length === 0) {
    return <FolderStateMessage text="Loading storage areas…" />;
  }

  if (rootsError !== null) {
    return <FolderStateMessage text={rootsError} actionLabel="Try again" onAction={reloadRoots} />;
  }

  if (roots.length === 0) {
    return (
      <FolderStateMessage
        text="Add a folder to get started."
        actionLabel="Add folder"
        onAction={() => void addRootFromDialog()}
      />
    );
  }

  if (currentRoot === null) {
    return <FolderStateMessage text="Select a storage area in the sidebar." />;
  }

  if (listing.error !== null) {
    return (
      <FolderStateMessage
        text={listing.error}
        actionLabel="Try again"
        onAction={() => listing.reload()}
      />
    );
  }

  if (listing.loading && listing.items.length === 0) {
    return <FolderStateMessage text="Loading folder…" />;
  }

  const tableSort: FileTableSortKey = sort === "modified" || sort === "size" ? sort : "name";
  const folderMenu =
    menu?.kind === "folder" ? folderCards.find((folder) => folder.id === menu.folderId) : undefined;

  return (
    <div className="flex min-h-0 flex-1">
      <div className="min-w-0 flex-1 overflow-y-auto px-7 py-6" onScroll={handleScroll}>
        <div className="flex items-start gap-4">
          <div className="min-w-0 flex-1">
            <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
              {currentFolderName}
            </h1>
            <p className="m-0 mt-1 text-base text-text-subtle" title={currentRoot.path}>
              {`${listing.files} files · ${listing.folders} folders here`}
              {listing.skipped > 0 ? ` · ${listing.skipped} entries skipped` : ""}
            </p>
          </div>

          <div className="flex flex-none items-center gap-2">
            <div
              role="group"
              aria-label="View"
              className="flex items-center gap-0.5 rounded-lg border border-border-default bg-surface-input p-0.5"
            >
              <ViewButton
                label="List"
                icon={<List size={15} strokeWidth={1.75} aria-hidden="true" />}
                active={view === "list"}
                onClick={() => changeView("list")}
              />
              <ViewButton
                label="Grid"
                icon={<LayoutGrid size={15} strokeWidth={1.75} aria-hidden="true" />}
                active={view === "grid"}
                onClick={() => changeView("grid")}
              />
            </div>
            <button
              type="button"
              onClick={showUnavailable}
              className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              <FolderPlus size={15} strokeWidth={1.75} aria-hidden="true" />
              New folder
            </button>
            <button
              type="button"
              onClick={showUnavailable}
              className="flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-medium text-text-strong hover:brightness-110"
            >
              <Upload size={15} strokeWidth={1.75} aria-hidden="true" />
              Upload
            </button>
          </div>
        </div>

        <SectionTitle title="Folders" count={listing.folders} />
        {folderCards.length === 0 ? (
          <p className="m-0 text-base text-text-placeholder">No subfolders in this folder.</p>
        ) : (
          <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
            {folderCards.map((folder) => (
              <FolderCard
                key={folder.id}
                folder={folder}
                onOpen={(target) => openFolder(currentRoot.root_id, target.id)}
                onContextMenu={(target, event) =>
                  setMenu({ kind: "folder", folderId: target.id, x: event.clientX, y: event.clientY })
                }
              />
            ))}
          </div>
        )}

        <SectionTitle
          title="Files in this folder"
          count={listing.files}
          right={
            <span className="text-sm text-text-faint">
              Right-click for actions · Ctrl+click to multi-select
            </span>
          }
        />

        {view === "list" ? (
          <FileTable
            files={files}
            selectedIds={selectedIds}
            anchorId={anchorId}
            sortKey={tableSort}
            sortDirection={order}
            onSelectionChange={handleSelection}
            onSortChange={handleSort}
            onOpen={openEntry}
            onContextMenu={(file, position) =>
              setMenu({ kind: "file", file: file as ExplorerFile, x: position.x, y: position.y })
            }
            onLoadMore={listing.nextCursor === null ? undefined : listing.loadMore}
            loadingMore={listing.loadingMore}
            emptyMessage="This folder has no files."
          />
        ) : (
          <FileGrid
            files={files}
            selectedIds={selectedIds}
            anchorId={anchorId}
            onSelectionChange={handleSelection}
            onOpen={openEntry}
            onContextMenu={(file, position) =>
              setMenu({ kind: "file", file: file as ExplorerFile, x: position.x, y: position.y })
            }
          />
        )}
      </div>

      {detailsOpen ? (
        <DetailsPanel
          file={detailFile}
          rootId={currentRoot.root_id}
          metadata={metadata.metadata}
          selectedCount={selectedIds.length}
          selectedSizeBytes={selectedSizeBytes}
          tags={ui.tags}
          tagPickerOpen={tagPickerOpen}
          onTagPickerOpenChange={setTagPickerOpen}
          onClose={onCloseDetails}
          onOpen={() => {
            if (detailFile !== null) {
              openEntry(detailFile);
            }
          }}
          onAction={showUnavailable}
          onAssignTag={assignTag}
          onCreateTag={createAndAssignTag}
          onUnassignTag={removeTag}
        />
      ) : null}

      {menu ? (
        <ContextMenu
          kind={menu.kind}
          x={menu.x}
          y={menu.y}
          folderColor={folderMenu ? folderMenu.color : undefined}
          onClose={() => setMenu(null)}
          onAction={showUnavailable}
          onOpen={
            menu.kind === "folder" && folderMenu
              ? () => openFolder(currentRoot.root_id, folderMenu.id)
              : undefined
          }
          onPin={
            menu.kind === "folder" && folderMenu
              ? () => void handlePin(folderMenu.id)
              : undefined
          }
          onAddTag={
            menu.kind === "file" && menu.file ? () => handleAddTag(menu.file!) : undefined
          }
          onFolderColor={
            menu.kind === "folder" && folderMenu
              ? (color) => void handleFolderColor(folderMenu.id, color)
              : undefined
          }
        />
      ) : null}

      {toast ? (
        <Toast
          message={toast.message}
          tone={toast.tone}
          actionLabel={toast.actionLabel}
          onAction={toast.onAction}
        />
      ) : null}
    </div>
  );
}

function FolderStateMessage({
  text,
  actionLabel,
  onAction,
}: {
  text: string;
  actionLabel?: string;
  onAction?: () => void;
}) {
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center px-7 py-6">
      <div className="flex max-w-md flex-col items-center gap-3 rounded-xl border border-dashed border-border-strong bg-surface-card px-6 py-8 text-center">
        <p className="m-0 text-base text-text-placeholder">{text}</p>
        {actionLabel === undefined || onAction === undefined ? null : (
          <button
            type="button"
            onClick={onAction}
            className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
          >
            <FolderPlus size={14} strokeWidth={1.75} aria-hidden="true" />
            {actionLabel}
          </button>
        )}
      </div>
    </div>
  );
}

function SectionTitle({
  title,
  count,
  right,
}: {
  title: string;
  count: number;
  right?: ReactNode;
}) {
  return (
    <div className="mb-3 mt-6 flex items-center gap-2">
      <h2 className="m-0 text-lg font-semibold text-text-primary">{title}</h2>
      <span className="rounded-xs bg-surface-hover px-1.5 py-0.5 text-sm text-text-faint">
        {count}
      </span>
      <span className="flex-1" />
      {right}
    </div>
  );
}

function ViewButton({
  label,
  icon,
  active,
  onClick,
}: {
  label: string;
  icon: ReactNode;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={`flex h-7 items-center gap-1.5 rounded-md px-2.5 text-base ${
        active ? "bg-surface-hover-strong text-text-primary" : "text-text-faint hover:text-text-secondary"
      }`}
    >
      {icon}
      {label}
    </button>
  );
}
