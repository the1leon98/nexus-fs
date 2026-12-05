import { useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { FolderPlus, LayoutGrid, List, Upload } from "lucide-react";
import type { FileEntry, FolderCardData, FolderColor } from "../demo/demoData";
import { demoFiles, demoFolder, demoSubfolders } from "../demo/demoData";
import { sortFiles, type SortDirection, type SortKey } from "../lib/fileList";
import { ContextMenu } from "../components/ContextMenu";
import { DetailsPanel } from "../components/DetailsPanel";
import { FileGrid } from "../components/FileGrid";
import { FileTable } from "../components/FileTable";
import { FolderCard } from "../components/FolderCard";
import { Toast } from "../components/Toast";
import { useDemoWorkspace } from "../app/demoWorkspace";

type ViewMode = "list" | "grid";

/**
 * The approved Explorer screen starts with two files selected ("2 selected · 3.0 MB",
 * UI_SPEC.md 3.4 and `explorer.png`), so the demo does the same on first load.
 */
const initialSelectionIds = ["file-brand-guidelines", "file-copy-deck"] as const;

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
  readonly file?: FileEntry;
  readonly folderId?: string;
}

interface ExplorerPageProps {
  readonly detailsOpen: boolean;
  readonly onCloseDetails: () => void;
}

/** Explorer with list/grid views, selection, details panel and context menus (UI_SPEC.md 4.2). */
export function ExplorerPage({ detailsOpen, onCloseDetails }: ExplorerPageProps) {
  const { setSelectedFiles } = useDemoWorkspace();
  const [view, setView] = useState<ViewMode>("list");
  const [sortKey, setSortKey] = useState<SortKey>("name");
  const [sortDirection, setSortDirection] = useState<SortDirection>("asc");
  const [selectedIds, setSelectedIds] = useState<readonly string[]>(initialSelectionIds);
  const [anchorId, setAnchorId] = useState<string | null>(initialSelectionIds[0]);
  const [detailFileId, setDetailFileId] = useState<string | null>(
    initialSelectionIds[initialSelectionIds.length - 1] ?? null,
  );
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [folderColors, setFolderColors] = useState<Record<string, FolderColor>>(() =>
    Object.fromEntries(demoSubfolders.map((folder) => [folder.id, folder.color])),
  );

  const sortedFiles = useMemo(
    () => sortFiles(demoFiles, sortKey, sortDirection),
    [sortKey, sortDirection],
  );

  const selectedFiles = useMemo(
    () => sortedFiles.filter((file) => selectedIds.includes(file.id)),
    [sortedFiles, selectedIds],
  );
  const selectedSizeBytes = selectedFiles.reduce((sum, file) => sum + file.sizeBytes, 0);
  const detailFile = selectedFiles.find((file) => file.id === detailFileId) ?? null;

  useEffect(() => {
    setSelectedFiles(selectedFiles);
  }, [selectedFiles, setSelectedFiles]);

  // Leaving the Explorer clears the selection shown in the status bar.
  useEffect(() => () => setSelectedFiles([]), [setSelectedFiles]);

  function handleSelection(ids: string[], anchor: string | null) {
    setSelectedIds(ids);
    setAnchorId(anchor);
    setDetailFileId(ids[ids.length - 1] ?? null);
  }

  function showUnavailable() {
    setToast({ message: "Available in a later version", tone: "info" });
  }

  function handleSort(key: SortKey, direction: SortDirection) {
    setSortKey(key);
    setSortDirection(direction);
  }

  function handleFolderColor(folderId: string, color: FolderColor) {
    const previous = folderColors[folderId];
    setFolderColors((current) => ({ ...current, [folderId]: color }));
    setToast({
      message: "Folder color updated",
      tone: "success",
      actionLabel: "Undo",
      onAction: () => {
        setFolderColors((current) => ({ ...current, [folderId]: previous ?? "grey" }));
        setToast(null);
      },
    });
  }

  const folderMenu = menu?.kind === "folder"
    ? demoSubfolders.find((folder) => folder.id === menu.folderId)
    : undefined;

  return (
    <div className="flex min-h-0 flex-1">
      <div className="min-w-0 flex-1 overflow-y-auto px-7 py-6">
        <div className="flex items-start gap-4">
          <div className="min-w-0 flex-1">
            <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
              {demoFolder.name}
            </h1>
            <p className="m-0 mt-1 text-base text-text-subtle">{demoFolder.meta}</p>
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
                onClick={() => setView("list")}
              />
              <ViewButton
                label="Grid"
                icon={<LayoutGrid size={15} strokeWidth={1.75} aria-hidden="true" />}
                active={view === "grid"}
                onClick={() => setView("grid")}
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

        <SectionTitle title="Folders" count={demoSubfolders.length} />
        <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
          {demoSubfolders.map((folder) => (
            <FolderCard
              key={folder.id}
              folder={{ ...folder, color: folderColors[folder.id] ?? folder.color }}
              onOpen={showUnavailable}
              onContextMenu={(target: FolderCardData, event) =>
                setMenu({ kind: "folder", folderId: target.id, x: event.clientX, y: event.clientY })
              }
            />
          ))}
        </div>

        <SectionTitle
          title="Files in this folder"
          count={sortedFiles.length}
          right={
            <span className="text-sm text-text-faint">
              Right-click for actions · Ctrl+click to multi-select
            </span>
          }
        />

        {view === "list" ? (
          <FileTable
            files={sortedFiles}
            selectedIds={selectedIds}
            anchorId={anchorId}
            sortKey={sortKey}
            sortDirection={sortDirection}
            onSelectionChange={handleSelection}
            onSortChange={handleSort}
            onOpen={showUnavailable}
            onContextMenu={(file, position) =>
              setMenu({ kind: "file", file, x: position.x, y: position.y })
            }
          />
        ) : (
          <FileGrid
            files={sortedFiles}
            selectedIds={selectedIds}
            anchorId={anchorId}
            onSelectionChange={handleSelection}
            onOpen={showUnavailable}
            onContextMenu={(file, position) =>
              setMenu({ kind: "file", file, x: position.x, y: position.y })
            }
          />
        )}
      </div>

      {detailsOpen ? (
        <DetailsPanel
          file={detailFile}
          selectedCount={selectedIds.length}
          selectedSizeBytes={selectedSizeBytes}
          onClose={onCloseDetails}
          onAction={showUnavailable}
        />
      ) : null}

      {menu ? (
        <ContextMenu
          kind={menu.kind}
          x={menu.x}
          y={menu.y}
          folderColor={folderMenu ? folderColors[folderMenu.id] : undefined}
          onClose={() => setMenu(null)}
          onAction={showUnavailable}
          onFolderColor={
            menu.kind === "folder" && folderMenu
              ? (color) => handleFolderColor(folderMenu.id, color)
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
