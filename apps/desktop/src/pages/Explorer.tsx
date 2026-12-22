import { useEffect, useMemo, useRef, useState } from "react";
import type { MouseEvent, ReactNode, UIEvent } from "react";
import { FolderPlus, LayoutGrid, List, Upload } from "lucide-react";
import type { FileEntry, FolderCardData, FolderColor } from "../demo/demoData";
import type { FilesListParams, PathRef } from "../generated/protocol";
import { useFileMetadata } from "../data/useFolder";
import { pendingAgentsByPath, useAgentAccess } from "../data/useAgentAccess";
import { useApprovals } from "../data/useApprovals";
import { useOperations } from "../data/useOperations";
import { useWorkspace } from "../app/workspace";
import { useUiData } from "../app/uiData";
import { getPreferenceStorage } from "../app/sidebarState";
import {
  readViewPreference,
  writeViewPreference,
  type ExplorerView,
} from "../app/viewState";
import { NexusCallError, nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";
import { describeOperationError } from "../lib/operationText";
import { operationTouchesFolder } from "../lib/operations";
import {
  baseName,
  isEditableTarget,
  isPlainControl,
  joinRelative,
} from "../lib/shortcuts";
import { toExplorerFile, type ExplorerFile } from "../lib/fileRows";
import { FOLDER_PAGE_SIZE } from "../data/useFolder";
import { summaryKey, useFolderSummaries } from "../data/useFolderSummaries";
import { keepSelection, sameSelection } from "../lib/selection";
import { FileTable, type FileTableSortKey } from "../components/FileTable";
import { FileGrid } from "../components/FileGrid";
import { DetailsPanel } from "../components/DetailsPanel";
import { FolderCard } from "../components/FolderCard";
import { ContextMenu } from "../components/ContextMenu";
import { ConflictDialog } from "../components/ConflictDialog";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { MoveToDialog } from "../components/MoveToDialog";
import { PromptDialog } from "../components/PromptDialog";
import { AddToProjectDialog } from "../components/AddToProjectDialog";
import { Toast } from "../components/Toast";

type ViewMode = ExplorerView;
type ConflictPolicy = "rename" | "replace";

/** Most entries one operation may touch (SECURITY.md 5, `files.delete`/`files.move`). */
const MAX_OPERATION_ITEMS = 1000;

interface ToastState {
  readonly message: string;
  readonly tone: "success" | "info" | "error";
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

interface ConflictState {
  readonly names: readonly string[];
  readonly canReplace: boolean;
  readonly apply: (policy: ConflictPolicy) => void;
}

interface PreviewState {
  readonly title: string;
  readonly message: string;
  readonly run: () => void;
}

interface UndoConfirmState {
  readonly opId: string;
  readonly summary: string;
}

interface ClipboardState {
  readonly rootId: string;
  /** The copied entries themselves, so they can be pasted into any folder of the same root. */
  readonly targets: readonly { readonly relPath: string; readonly name: string }[];
}

interface ExplorerPageProps {
  readonly detailsOpen: boolean;
  readonly onCloseDetails: () => void;
  readonly onOpenDetails: () => void;
  readonly onOpenAi?: () => void;
  /** Opens Settings → AI agents. */
  readonly onManageAgents?: () => void;
}

/** One entry of a file action: the root-relative path and the name shown in dialogs. */
interface EntryTarget {
  readonly relPath: string;
  readonly name: string;
}

const NO_LABELS: readonly [string, string] = ["", ""];

function asTargets(files: readonly ExplorerFile[]): EntryTarget[] {
  return files.map((file) => ({ relPath: file.id, name: file.name }));
}

function targetOf(rootId: string, relPath: string): PathRef {
  return { root_id: rootId, rel_path: relPath };
}

function isAlreadyExists(reason: unknown): boolean {
  return reason instanceof NexusCallError && reason.code === "ALREADY_EXISTS";
}

/** Explorer with real folders and files from the core (UI_SPEC.md 4.2). */
export function ExplorerPage({
  detailsOpen,
  onCloseDetails,
  onOpenDetails,
  onOpenAi,
  onManageAgents,
}: ExplorerPageProps) {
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
    createManagedFolder,
    setSelection,
    reveal,
    clearReveal,
    addAiContextFiles,
  } = useWorkspace();
  const ui = useUiData();
  const operations = useOperations();
  const { approvals } = useApprovals();
  const agentAccess = useAgentAccess(currentRoot?.root_id ?? null);

  const [view, setViewState] = useState<ViewMode>(() =>
    readViewPreference(getPreferenceStorage()),
  );
  const [selectedIds, setSelectedIds] = useState<readonly string[]>([]);
  const [anchorId, setAnchorId] = useState<string | null>(null);
  /** Ctrl+A selects the whole folder without loading it; the rows only mark what is loaded. */
  const [allSelected, setAllSelected] = useState(false);
  const [selectedFolderIds, setSelectedFolderIds] = useState<readonly string[]>(
    [],
  );
  const [detailFileId, setDetailFileId] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [tagPickerOpen, setTagPickerOpen] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [deleteFiles, setDeleteFiles] = useState<
    readonly EntryTarget[] | null
  >(null);
  const [conflict, setConflict] = useState<ConflictState | null>(null);
  const [preview, setPreview] = useState<PreviewState | null>(null);
  const [moveFiles, setMoveFiles] = useState<readonly EntryTarget[] | null>(
    null,
  );
  const [newFolderOpen, setNewFolderOpen] = useState(false);
  const [addToProject, setAddToProject] = useState<readonly PathRef[] | null>(
    null,
  );
  const [undoConfirm, setUndoConfirm] = useState<UndoConfirmState | null>(null);
  const [clipboard, setClipboard] = useState<ClipboardState | null>(null);
  const previousFiles = useRef<readonly ExplorerFile[]>([]);

  const pendingAgents = useMemo(
    () => pendingAgentsByPath(approvals, agentAccess.profiles),
    [agentAccess.profiles, approvals],
  );
  const files = useMemo<ExplorerFile[]>(
    () =>
      listing.items
        .filter((entry) => entry.kind !== "folder")
        .map((entry) => {
          const file = toExplorerFile(entry);
          const agent =
            currentRoot === null
              ? undefined
              : pendingAgents.get(
                  `${currentRoot.path.replace(/\\$/, "")}\\${entry.rel_path}`.toLowerCase(),
                );
          return agent === undefined ? file : { ...file, approvalAgent: agent };
        }),
    [currentRoot, listing.items, pendingAgents],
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
  /**
   * What the status bar and the actions see: every entry of the folder (folders included) or
   * exactly the clicked ones (S6-07 step 6).
   */
  const selectedCount = allSelected
    ? listing.files + listing.folders
    : selectedIds.length + selectedFolderIds.length;
  const selectedSizeBytes = allSelected
    ? null
    : selectedFiles.length === 0
      ? null
      : selectedFiles.reduce((sum, file) => sum + file.sizeBytes, 0);
  const selectionIncludesFolders =
    selectedFolderIds.length > 0 || (allSelected && listing.folders > 0);
  const reloadListing = listing.reload;

  // A new folder or sort starts with a clean selection and status line.
  useEffect(() => {
    setSelectedIds([]);
    setAllSelected(false);
    setSelectedFolderIds([]);
    setAnchorId(null);
    setDetailFileId(null);
    setTagPickerOpen(false);
    setRenamingId(null);
    setSelection({ count: 0, sizeBytes: 0 });
  }, [currentRoot?.root_id, relPath, sort, order, setSelection]);

  // A colour or tag change is written to the NEXUS database; the listing then shows the new state.
  useEffect(() => {
    if (ui.revision > 0) {
      reloadListing();
    }
  }, [reloadListing, ui.revision]);

  // An operation or an undo changes the folder; the recorded operation bumps the revision.
  useEffect(() => {
    if (operations.revision > 0) {
      reloadListing();
    }
  }, [operations.revision, reloadListing]);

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
    setSelection({
      count: selectedCount,
      sizeBytes: selectedSizeBytes,
    });
  }, [selectedCount, selectedSizeBytes, setSelection]);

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

  useEffect(
    () => () => setSelection({ count: 0, sizeBytes: 0 }),
    [setSelection],
  );

  function handleSelection(ids: string[], anchor: string | null) {
    setSelectedIds(ids);
    setAllSelected(false);
    setSelectedFolderIds([]);
    setAnchorId(anchor);
    setDetailFileId(ids[ids.length - 1] ?? null);
  }

  /**
   * Ctrl+A: mark the whole folder, including folder cards and entries that are not loaded yet
   * (Windows Explorer behaviour, S6-07 step 6).
   */
  function selectWholeFolder() {
    setSelectedIds([]);
    setAllSelected(true);
    setSelectedFolderIds(folders.map((folder) => folder.rel_path));
    setAnchorId(null);
    setDetailFileId(null);
  }

  function selectFolder(folder: FolderCardData, event: MouseEvent<HTMLElement>) {
    setSelectedIds([]);
    setAllSelected(false);
    setAnchorId(null);
    setDetailFileId(null);
    setSelectedFolderIds((current) => {
      if (!(event.ctrlKey || event.metaKey)) {
        return [folder.id];
      }
      return current.includes(folder.id)
        ? current.filter((id) => id !== folder.id)
        : [...current, folder.id];
    });
  }

  function changeView(next: ViewMode) {
    setViewState(next);
    writeViewPreference(getPreferenceStorage(), next);
  }

  // Esc clears the selection unless a menu, the tag picker or a text field owns the key.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      // An open dialog owns Escape; it closes the dialog, not the selection behind it.
      if (
        event.key !== "Escape" ||
        menu !== null ||
        tagPickerOpen ||
        document.querySelector('[role="dialog"]') !== null
      ) {
        return;
      }
      const target = event.target;
      if (
        target instanceof HTMLElement &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable)
      ) {
        return;
      }
      setSelectedIds([]);
      setAllSelected(false);
      setSelectedFolderIds([]);
      setAnchorId(null);
      setDetailFileId(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [menu, tagPickerOpen]);

  function showUnavailable() {
    setToast({ message: "Available in a later version", tone: "info" });
  }

  function addFilesToAiContext(files: readonly ExplorerFile[]) {
    if (currentRoot === null || files.length === 0) {
      setToast({
        message: "Select at least one file to add to the AI context.",
        tone: "info",
      });
      return;
    }
    addAiContextFiles(
      files.map((file) => ({ root_id: currentRoot.root_id, path: file.id })),
    );
    setMenu(null);
    onOpenAi?.();
  }

  function showError(message: string) {
    setToast({ message, tone: "error" });
  }

  /**
   * Paths of the selection, fetched page by page only when an action needs them (S6-00).
   *
   * Ctrl+A never loads the rest of the listing into the view. Above the operation limit the hint
   * appears and nothing is sent, so a bulk action cannot half-succeed at the 1000-entry boundary.
   */
  async function selectionTargets(): Promise<readonly EntryTarget[] | null> {
    if (!allSelected) {
      return [
        ...selectedFiles.map((file) => ({ relPath: file.id, name: file.name })),
        ...folders
          .filter((folder) => selectedFolderIds.includes(folder.rel_path))
          .map((folder) => ({ relPath: folder.rel_path, name: folder.name })),
      ];
    }
    if (currentRoot === null) {
      return null;
    }
    if (listing.files + listing.folders > MAX_OPERATION_ITEMS) {
      setToast({
        message: `At most ${MAX_OPERATION_ITEMS} entries can be changed in one operation. Nothing was sent.`,
        tone: "error",
      });
      return null;
    }
    try {
      const collected: EntryTarget[] = [];
      let cursor: string | null = null;
      do {
        const params: FilesListParams = {
          root_id: currentRoot.root_id,
          rel_path: relPath,
          sort,
          order,
          limit: FOLDER_PAGE_SIZE,
        };
        if (cursor !== null) {
          params.cursor = cursor;
        }
        const page = await nexusCall({ method: "files.list", params });
        collected.push(
          ...page.items.map((entry) => ({
            relPath: entry.rel_path,
            name: entry.name,
          })),
        );
        cursor = page.next_cursor ?? null;
        if (collected.length > MAX_OPERATION_ITEMS) {
          break;
        }
      } while (cursor !== null);
      if (collected.length > MAX_OPERATION_ITEMS) {
        setToast({
          message: `At most ${MAX_OPERATION_ITEMS} entries can be changed in one operation. Nothing was sent.`,
          tone: "error",
        });
        return null;
      }
      return collected;
    } catch (reason) {
      showError(describeError(reason));
      return null;
    }
  }

  function handleSort(key: FileTableSortKey, direction: "asc" | "desc") {
    setSort(key, direction);
  }

  function showSuccess(
    message: string,
    undo?: { readonly opId: string; readonly summary: string },
  ) {
    setToast({
      message,
      tone: "success",
      actionLabel: undo === undefined ? undefined : "Undo",
      onAction:
        undo === undefined
          ? undefined
          : () => {
              void requestUndo(undo.opId, undo.summary);
            },
    });
  }

  async function afterOperation(
    result: {
      readonly op_id: string;
      readonly summary: string;
    },
    message: string,
    undoable = true,
  ) {
    reloadListing();
    if (undoable) {
      await operations.record(result.op_id);
      showSuccess(message, { opId: result.op_id, summary: result.summary });
    } else {
      await operations.record(result.op_id);
      setToast({ message, tone: "success" });
    }
  }

  async function requestUndo(opId: string, summary: string) {
    try {
      const result = await nexusCall({
        method: "ops.get",
        params: { op_id: opId },
      });
      if (await operationTouchesFolder(result.operation)) {
        setUndoConfirm({ opId, summary });
        return;
      }
      await performUndo(opId);
    } catch (reason) {
      showError(describeOperationError(reason));
    }
  }

  async function performUndo(opId: string) {
    setUndoConfirm(null);
    try {
      await operations.undo(opId);
      reloadListing();
      setToast({ message: "The operation was undone.", tone: "success" });
    } catch (reason) {
      showError(describeOperationError(reason));
    }
  }

  function requestUndoLast() {
    const last = operations.lastSessionOperation;
    if (last === null) {
      setToast({ message: "Nothing to undo from this session.", tone: "info" });
      return;
    }
    void requestUndo(last.op_id, last.summary);
  }

  function openConflict(
    names: readonly string[],
    canReplace: boolean,
    apply: (policy: ConflictPolicy) => void,
  ) {
    setConflict({ names, canReplace, apply });
  }

  async function handleFolderColor(folderId: string, color: FolderColor) {
    if (currentRoot === null) {
      return;
    }
    const previous = (folders.find((folder) => folder.rel_path === folderId)
      ?.color ?? "grey") as FolderColor;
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
      showError(describeError(reason));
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
      showError(describeError(reason));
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
      showError(describeError(reason));
      throw reason;
    }
  }

  async function createAndAssignTag(name: string) {
    try {
      const tag = await ui.createTag(name);
      await ui.assignTag(tag.tag_id, [tagTarget()]);
    } catch (reason) {
      showError(describeError(reason));
      throw reason;
    }
  }

  async function removeTag(tagId: string) {
    try {
      await ui.unassignTag(tagId, [tagTarget()]);
    } catch (reason) {
      showError(describeError(reason));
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
      showError(describeError(reason));
    });
  }

  // ---- File actions (S5-10) --------------------------------------------------------------

  async function createFolder(
    name: string,
    policy: ConflictPolicy | "fail" = "fail",
  ) {
    if (currentRoot === null) {
      return;
    }
    setNewFolderOpen(false);
    try {
      const result = await nexusCall({
        method: "files.create",
        params: {
          target: targetOf(currentRoot.root_id, joinRelative(relPath, name)),
          kind: "folder",
          conflict: policy,
        },
      });
      await afterOperation(result, `Created folder “${name}”`);
    } catch (reason) {
      if (isAlreadyExists(reason) && policy === "fail") {
        // A folder cannot replace another entry; “Keep both” and “Skip” remain useful.
        openConflict([name], false, (next) => void createFolder(name, next));
      } else {
        showError(describeOperationError(reason));
      }
    }
  }

  function beginRename(file: ExplorerFile) {
    setSelectedIds([file.id]);
    setAnchorId(file.id);
    setDetailFileId(file.id);
    setRenamingId(file.id);
  }

  async function submitRename(file: ExplorerFile, name: string) {
    setRenamingId(null);
    if (currentRoot === null) {
      return;
    }
    const trimmed = name.trim();
    if (trimmed.length === 0 || trimmed === file.name) {
      return;
    }
    try {
      const result = await nexusCall({
        method: "files.rename",
        params: {
          target: targetOf(currentRoot.root_id, file.id),
          new_name: trimmed,
        },
      });
      await afterOperation(result, `Renamed “${file.name}” to “${trimmed}”`);
    } catch (reason) {
      if (isAlreadyExists(reason)) {
        showError("An entry with this name already exists.");
      } else {
        showError(describeOperationError(reason));
      }
    }
  }

  function requestDelete(
    targets: readonly { readonly relPath: string; readonly name: string }[],
  ) {
    if (targets.length === 0) {
      return;
    }
    setDeleteFiles(targets);
  }

  async function performDelete(
    targets: readonly { readonly relPath: string; readonly name: string }[],
  ) {
    setDeleteFiles(null);
    if (currentRoot === null) {
      return;
    }
    const count = targets.length;
    try {
      const result = await nexusCall({
        method: "files.delete",
        params: {
          targets: targets.map((target) =>
            targetOf(currentRoot.root_id, target.relPath),
          ),
        },
      });
      const entries = count === 1 ? "1 entry" : `${count} entries`;
      await afterOperation(
        result,
        `Moved ${entries} to the recycle bin. You can restore them in Windows Explorer.`,
        false,
      );
    } catch (reason) {
      showError(describeOperationError(reason));
    }
  }

  function copyToClipboard(
    targets: readonly { readonly relPath: string; readonly name: string }[],
  ) {
    if (currentRoot === null || targets.length === 0) {
      return;
    }
    setClipboard({
      rootId: currentRoot.root_id,
      targets,
    });
    setToast({
      message: `${targets.length === 1 ? "1 entry" : `${targets.length} entries`} ready to paste`,
      tone: "info",
    });
  }

  async function performCopy(
    targets: readonly { readonly relPath: string; readonly name: string }[],
    destRel: string,
    policy: ConflictPolicy | "fail",
  ) {
    if (currentRoot === null) {
      return;
    }
    const names = targets.map((target) => target.name);
    const run = (next: ConflictPolicy | "fail") =>
      performCopy(targets, destRel, next);
    try {
      const result = await nexusCall({
        method: "files.copy",
        params: {
          targets: targets.map((target) =>
            targetOf(currentRoot.root_id, target.relPath),
          ),
          target_dir: targetOf(currentRoot.root_id, destRel),
          conflict: policy,
        },
      });
      const count = targets.length;
      await afterOperation(
        result,
        `Copied ${count === 1 ? "1 entry" : `${count} entries`}`,
      );
    } catch (reason) {
      if (isAlreadyExists(reason)) {
        openConflict(names, true, run);
      } else {
        showError(describeOperationError(reason));
      }
    }
  }

  async function pasteClipboard() {
    if (clipboard === null) {
      setToast({ message: "Copy a file first (Ctrl+C).", tone: "info" });
      return;
    }
    if (currentRoot === null || clipboard.rootId !== currentRoot.root_id) {
      showError("Copying is only possible within the same storage area.");
      return;
    }
    // The copied entries may live in another folder of the same root; the core reports
    // NOT_FOUND if one of them is gone by now.
    const sources = clipboard.targets;
    if (sources.length > MAX_OPERATION_ITEMS) {
      showError(
        `At most ${MAX_OPERATION_ITEMS} entries can be changed in one operation. Nothing was sent.`,
      );
      return;
    }
    if (sources.length > 1) {
      await previewThen(
        async () => {
          const result = await nexusCall({
            method: "files.copy",
            params: {
              targets: sources.map((target) =>
                targetOf(currentRoot.root_id, target.relPath),
              ),
              target_dir: targetOf(currentRoot.root_id, relPath),
              conflict: "fail",
              dry_run: true,
            },
          });
          return result.status === "previewed"
            ? `${result.summary}. Files land in this folder, so NEXUS will ask before overwriting.`
            : result.summary;
        },
        `Copy ${sources.length} entries?`,
        () => void performCopy(sources, relPath, "fail"),
        {
          names: sources.map((target) => target.name),
          run: (policy) => void performCopy(sources, relPath, policy),
        },
      );
      return;
    }
    await performCopy(sources, relPath, "fail");
  }

  async function performMove(
    targets: readonly { readonly relPath: string; readonly name: string }[],
    destRel: string,
    policy: ConflictPolicy | "fail",
  ) {
    if (currentRoot === null) {
      return;
    }
    const names = targets.map((target) => target.name);
    const run = (next: ConflictPolicy | "fail") =>
      performMove(targets, destRel, next);
    try {
      const result = await nexusCall({
        method: "files.move",
        params: {
          targets: targets.map((target) =>
            targetOf(currentRoot.root_id, target.relPath),
          ),
          target_dir: targetOf(currentRoot.root_id, destRel),
          conflict: policy,
        },
      });
      const count = targets.length;
      await afterOperation(
        result,
        `Moved ${count === 1 ? "1 entry" : `${count} entries`} to “${destRel.length === 0 ? currentRoot.display_name : baseName(destRel)}”`,
      );
    } catch (reason) {
      if (isAlreadyExists(reason)) {
        openConflict(names, true, run);
      } else {
        showError(describeOperationError(reason));
      }
    }
  }

  async function previewThen(
    dryRun: () => Promise<string>,
    title: string,
    run: () => void,
    conflictAction?: {
      readonly names: readonly string[];
      readonly run: (policy: ConflictPolicy) => void;
    },
  ) {
    try {
      const message = await dryRun();
      setPreview({ title, message, run });
    } catch (reason) {
      if (isAlreadyExists(reason)) {
        if (conflictAction !== undefined) {
          openConflict(conflictAction.names, true, conflictAction.run);
        } else {
          showError(
            "An entry with this name already exists. Choose the entries again.",
          );
        }
      } else {
        showError(describeOperationError(reason));
      }
    }
  }

  function openMoveFor(
    targets: readonly { readonly relPath: string; readonly name: string }[],
  ) {
    if (targets.length === 0) {
      return;
    }
    setMoveFiles(targets);
  }

  async function moveToFolder(
    targets: readonly { readonly relPath: string; readonly name: string }[],
    destRel: string,
  ) {
    setMoveFiles(null);
    if (targets.length < 2) {
      await performMove(targets, destRel, "fail");
      return;
    }
    await previewThen(
      async () => {
        const result = await nexusCall({
          method: "files.move",
          params: {
            targets: targets.map((target) =>
              targetOf(currentRoot!.root_id, target.relPath),
            ),
            target_dir: targetOf(currentRoot!.root_id, destRel),
            conflict: "fail",
            dry_run: true,
          },
        });
        return result.summary;
      },
      `Move ${targets.length} entries?`,
      () => void performMove(targets, destRel, "fail"),
      {
        names: targets.map((target) => target.name),
        run: (policy) => void performMove(targets, destRel, policy),
      },
    );
  }

  // File keys only work outside a text field and outside an open dialog (task S5-10).
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isEditableTarget(event.target)) {
        return;
      }
      if (
        menu !== null ||
        tagPickerOpen ||
        renamingId !== null ||
        deleteFiles !== null ||
        conflict !== null ||
        preview !== null ||
        moveFiles !== null ||
        newFolderOpen ||
        undoConfirm !== null
      ) {
        return;
      }
      const ctrl = isPlainControl(event);
      const key = event.key.toLowerCase();

      if (event.key === "F2") {
        if (
          allSelected ||
          selectedFolderIds.length > 0 ||
          selectedFiles.length !== 1
        ) {
          setToast({ message: "Select one file to rename.", tone: "info" });
          return;
        }
        event.preventDefault();
        beginRename(selectedFiles[0]!);
        return;
      }
      if (event.key === "Delete") {
        if (selectedCount === 0) {
          return;
        }
        event.preventDefault();
        void selectionTargets().then((targets) => {
          if (targets !== null) {
            requestDelete(targets);
          }
        });
        return;
      }
      if (ctrl && !event.shiftKey && key === "c") {
        if (selectedCount === 0) {
          return;
        }
        event.preventDefault();
        if (!allSelected) {
          copyToClipboard([
            ...selectedFiles.map((file) => ({ relPath: file.id, name: file.name })),
            ...folders
              .filter((folder) => selectedFolderIds.includes(folder.rel_path))
              .map((folder) => ({ relPath: folder.rel_path, name: folder.name })),
          ]);
          return;
        }
        void selectionTargets().then((targets) => {
          if (targets !== null) {
            copyToClipboard(targets);
          }
        });
        return;
      }
      if (ctrl && !event.shiftKey && key === "v") {
        event.preventDefault();
        void pasteClipboard();
        return;
      }
      if (ctrl && event.shiftKey && key === "m") {
        if (selectedCount === 0) {
          return;
        }
        event.preventDefault();
        void selectionTargets().then((targets) => {
          if (targets !== null) {
            openMoveFor(targets);
          }
        });
        return;
      }
      if (ctrl && !event.shiftKey && key === "z") {
        event.preventDefault();
        requestUndoLast();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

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
    return (
      <FolderStateMessage
        text={rootsError}
        actionLabel="Try again"
        onAction={reloadRoots}
      />
    );
  }

  if (roots.length === 0) {
    return (
      <FolderStateMessage
        text="Add a folder to get started."
        actionLabel="Add folder"
        onAction={() => void addRootFromDialog()}
        secondaryLabel="Create NEXUS folder"
        onSecondary={() => void createManagedFolder()}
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

  const tableSort: FileTableSortKey =
    sort === "modified" || sort === "size" ? sort : "name";
  const folderMenu =
    menu?.kind === "folder"
      ? folderCards.find((folder) => folder.id === menu.folderId)
      : undefined;
  const menuFiles =
    menu?.kind === "file" && menu.file
      ? selectedFiles.some((file) => file.id === menu.file!.id)
        ? selectedFiles
        : [menu.file]
      : [];

  return (
    <div className="flex min-h-0 flex-1">
      <div
        className="min-w-0 flex-1 overflow-y-auto px-7 pb-8 pt-6"
        onScroll={handleScroll}
      >
        <div className="flex items-end gap-3">
          <div className="min-w-0 flex-1">
            <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
              {currentFolderName}
            </h1>
            <p
              className="m-0 mt-1 text-base text-text-subtle"
              title={currentRoot.path}
            >
              {`${listing.files} files · ${listing.folders} folders here`}
              {listing.skipped > 0
                ? ` · ${listing.skipped} entries skipped`
                : ""}
            </p>
          </div>

          <div className="flex flex-none items-center gap-3">
            <div
              role="group"
              aria-label="View"
              className="flex items-center gap-0.5 rounded-lg border border-border-default bg-surface-input p-[3px]"
            >
              <ViewButton
                label="List"
                icon={<List size={15} strokeWidth={1.75} aria-hidden="true" />}
                active={view === "list"}
                onClick={() => changeView("list")}
              />
              <ViewButton
                label="Grid"
                icon={
                  <LayoutGrid size={15} strokeWidth={1.75} aria-hidden="true" />
                }
                active={view === "grid"}
                onClick={() => changeView("grid")}
              />
            </div>
            <button
              type="button"
              onClick={() => setNewFolderOpen(true)}
              className="flex h-[34px] items-center gap-[7px] rounded-lg border border-border-strong bg-surface-input px-3 text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              <FolderPlus size={15} strokeWidth={1.75} aria-hidden="true" />
              New folder
            </button>
            <button
              type="button"
              onClick={showUnavailable}
              className="flex h-[34px] items-center gap-[7px] rounded-lg border border-accent-button bg-accent-button px-3.5 text-base font-semibold text-text-strong hover:brightness-110"
            >
              <Upload size={15} strokeWidth={1.75} aria-hidden="true" />
              Upload
            </button>
          </div>
        </div>

        <SectionTitle title="Folders" count={listing.folders} />
        {folderCards.length === 0 ? (
          <p className="m-0 text-base text-text-placeholder">
            No subfolders in this folder.
          </p>
        ) : (
          <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
            {folderCards.map((folder) => (
              <FolderCard
                key={folder.id}
                folder={folder}
                selected={selectedFolderIds.includes(folder.id)}
                onSelect={selectFolder}
                onOpen={(target) => openFolder(currentRoot.root_id, target.id)}
                onContextMenu={(target, event) => {
                  if (!selectedFolderIds.includes(target.id)) {
                    setSelectedFolderIds([target.id]);
                    setSelectedIds([]);
                    setAllSelected(false);
                    setDetailFileId(null);
                  }
                  setMenu({
                    kind: "folder",
                    folderId: target.id,
                    x: event.clientX,
                    y: event.clientY,
                  });
                }}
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
            allSelected={allSelected}
            onSelectionChange={handleSelection}
            onSelectAll={selectWholeFolder}
            sortKey={tableSort}
            sortDirection={order}
            onSortChange={handleSort}
            onOpen={openEntry}
            onContextMenu={(file, position) =>
              setMenu({
                kind: "file",
                file: file as ExplorerFile,
                x: position.x,
                y: position.y,
              })
            }
            onLoadMore={
              listing.nextCursor === null ? undefined : listing.loadMore
            }
            loadingMore={listing.loadingMore}
            emptyMessage="This folder has no files."
            renamingId={renamingId}
            onRenameSubmit={(file, name) =>
              void submitRename(file as ExplorerFile, name)
            }
            onRenameCancel={() => setRenamingId(null)}
          />
        ) : (
          <FileGrid
            files={files}
            selectedIds={selectedIds}
            anchorId={anchorId}
            allSelected={allSelected}
            onSelectionChange={handleSelection}
            onSelectAll={selectWholeFolder}
            onOpen={openEntry}
            onContextMenu={(file, position) =>
              setMenu({
                kind: "file",
                file: file as ExplorerFile,
                x: position.x,
                y: position.y,
              })
            }
            renamingId={renamingId}
            onRenameSubmit={(file, name) =>
              void submitRename(file as ExplorerFile, name)
            }
            onRenameCancel={() => setRenamingId(null)}
          />
        )}
      </div>

      {detailsOpen ? (
        <DetailsPanel
          file={detailFile}
          rootId={currentRoot.root_id}
          metadata={metadata.metadata}
          selectedCount={selectedCount}
          selectedNoun={selectionIncludesFolders ? "items" : "files"}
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
          onAction={(label) => {
            if (label === "Add to AI context") {
              addFilesToAiContext(selectedFiles);
            } else {
              showUnavailable();
            }
          }}
          agentAccess={agentAccess}
          onManageAgents={() => (onManageAgents ? onManageAgents() : showUnavailable())}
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
          onAction={(label) => {
            if (label === "Add to AI context") {
              addFilesToAiContext(menuFiles);
            } else if (label === "Share with agent…" && onManageAgents) {
              onManageAgents();
            } else {
              showUnavailable();
            }
          }}
          onOpen={
            menu.kind === "folder" && folderMenu
              ? () => openFolder(currentRoot.root_id, folderMenu.id)
              : menu.file
                ? () => openEntry(menu.file!)
                : undefined
          }
          onPin={
            menu.kind === "folder" && folderMenu
              ? () => void handlePin(folderMenu.id)
              : undefined
          }
          onAddTag={
            menu.kind === "file" && menu.file
              ? () => handleAddTag(menu.file!)
              : undefined
          }
          onAddToProject={
            menu.kind === "file" && currentRoot
              ? () =>
                  setAddToProject(
                    menuFiles.map((file) => ({
                      root_id: currentRoot.root_id,
                      rel_path: file.id,
                    })),
                  )
              : undefined
          }
          onFolderColor={
            menu.kind === "folder" && folderMenu
              ? (color) => void handleFolderColor(folderMenu.id, color)
              : undefined
          }
          onRename={
            menu.kind === "file" && menu.file
              ? () => beginRename(menu.file!)
              : undefined
          }
          onCopy={
            menu.kind === "file"
              ? () => copyToClipboard(asTargets(menuFiles))
              : undefined
          }
          onMove={
            menu.kind === "file"
              ? () => openMoveFor(asTargets(menuFiles))
              : undefined
          }
          onDelete={
            menu.kind === "file"
              ? () => requestDelete(asTargets(menuFiles))
              : undefined
          }
          onShowHistory={
            menu.kind === "file"
              ? () =>
                  setToast({
                    message: "See Activity for the full history.",
                    tone: "info",
                  })
              : undefined
          }
        />
      ) : null}

      {newFolderOpen ? (
        <PromptDialog
          title="New folder"
          label="Folder name"
          initialValue="New folder"
          confirmLabel="Create folder"
          onConfirm={(name) => void createFolder(name)}
          onCancel={() => setNewFolderOpen(false)}
        />
      ) : null}

      {addToProject !== null ? (
        <AddToProjectDialog
          targets={addToProject}
          onClose={() => setAddToProject(null)}
          onAdded={(project) => {
            setAddToProject(null);
            setToast({
              message: `Added to “${project.name}”`,
              tone: "success",
            });
          }}
        />
      ) : null}

      {deleteFiles !== null ? (
        <ConfirmDialog
          title="Move to the recycle bin?"
          message={`Move ${deleteFiles.length} ${deleteFiles.length === 1 ? "entry" : "entries"} to the Windows recycle bin?`}
          detail="NEXUS never deletes permanently. You can restore deleted files in Windows Explorer."
          confirmLabel="Move to recycle bin"
          tone="danger"
          onConfirm={() => void performDelete(deleteFiles)}
          onCancel={() => setDeleteFiles(null)}
        />
      ) : null}

      {conflict !== null ? (
        <ConflictDialog
          names={conflict.names}
          canReplace={conflict.canReplace}
          onCancel={() => setConflict(null)}
          onSkip={() => {
            setConflict(null);
            setToast({ message: "Nothing was changed.", tone: "info" });
          }}
          onRename={() => {
            const apply = conflict.apply;
            setConflict(null);
            apply("rename");
          }}
          onReplace={() => {
            const apply = conflict.apply;
            setConflict(null);
            apply("replace");
          }}
        />
      ) : null}

      {preview !== null ? (
        <ConfirmDialog
          title={preview.title}
          message={preview.message}
          detail="Nothing has been changed yet. The preview came from a dry run."
          confirmLabel="Continue"
          onConfirm={() => {
            const run = preview.run;
            setPreview(null);
            run();
          }}
          onCancel={() => setPreview(null)}
        />
      ) : null}

      {moveFiles !== null ? (
        <MoveToDialog
          rootId={currentRoot.root_id}
          rootName={currentRoot.display_name}
          currentRelPath={relPath}
          count={moveFiles.length}
          onConfirm={(destRel) => void moveToFolder(moveFiles, destRel)}
          onCancel={() => setMoveFiles(null)}
        />
      ) : null}

      {undoConfirm !== null ? (
        <ConfirmDialog
          title="Undo this operation?"
          message={`Undo “${undoConfirm.summary}”?`}
          detail="This operation created or copied a folder. Undoing it moves the whole folder and everything inside it to the Windows recycle bin."
          confirmLabel="Undo"
          tone="danger"
          onConfirm={() => void performUndo(undoConfirm.opId)}
          onCancel={() => setUndoConfirm(null)}
        />
      ) : null}

      {toast ? (
        <Toast
          message={toast.message}
          tone={toast.tone}
          actionLabel={toast.actionLabel}
          onAction={toast.onAction}
          onClose={() => setToast(null)}
        />
      ) : null}
    </div>
  );
}

function FolderStateMessage({
  text,
  actionLabel,
  onAction,
  secondaryLabel,
  onSecondary,
}: {
  text: string;
  actionLabel?: string;
  onAction?: () => void;
  secondaryLabel?: string;
  onSecondary?: () => void;
}) {
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center px-7 py-6">
      <div className="flex max-w-md flex-col items-center gap-3 rounded-xl border border-dashed border-border-strong bg-surface-card px-6 py-8 text-center">
        <p className="m-0 text-base text-text-placeholder">{text}</p>
        <div className="flex flex-wrap items-center justify-center gap-2">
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
          {secondaryLabel === undefined || onSecondary === undefined ? null : (
            <button
              type="button"
              onClick={onSecondary}
              className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-panel px-3 text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              {secondaryLabel}
            </button>
          )}
        </div>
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
    <div className="mb-3 mt-7 flex items-center gap-2 first-of-type:mt-6">
      <h2 className="m-0 text-lg font-semibold text-text-primary">{title}</h2>
      <span className="-ml-1 text-lg font-medium text-text-placeholder">{count}</span>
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
        active
          ? "bg-surface-hover-strong text-text-primary"
          : "text-text-faint hover:text-text-secondary"
      }`}
    >
      {icon}
      {label}
    </button>
  );
}
