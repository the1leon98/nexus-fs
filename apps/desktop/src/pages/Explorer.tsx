import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode, UIEvent } from "react";
import { FolderPlus, LayoutGrid, List, Upload } from "lucide-react";
import type { FileEntry, FolderCardData, FolderColor } from "../demo/demoData";
import type { PathRef } from "../generated/protocol";
import { useFileMetadata } from "../data/useFolder";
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
  readonly files: readonly ExplorerFile[];
}

interface ExplorerPageProps {
  readonly detailsOpen: boolean;
  readonly onCloseDetails: () => void;
  readonly onOpenDetails: () => void;
}

const NO_LABELS: readonly [string, string] = ["", ""];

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
  } = useWorkspace();
  const ui = useUiData();
  const operations = useOperations();

  const [view, setViewState] = useState<ViewMode>(() =>
    readViewPreference(getPreferenceStorage()),
  );
  const [selectedIds, setSelectedIds] = useState<readonly string[]>([]);
  const [anchorId, setAnchorId] = useState<string | null>(null);
  const [detailFileId, setDetailFileId] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [tagPickerOpen, setTagPickerOpen] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [deleteFiles, setDeleteFiles] = useState<
    readonly ExplorerFile[] | null
  >(null);
  const [conflict, setConflict] = useState<ConflictState | null>(null);
  const [preview, setPreview] = useState<PreviewState | null>(null);
  const [moveFiles, setMoveFiles] = useState<readonly ExplorerFile[] | null>(
    null,
  );
  const [newFolderOpen, setNewFolderOpen] = useState(false);
  const [addToProject, setAddToProject] = useState<readonly PathRef[] | null>(
    null,
  );
  const [undoConfirm, setUndoConfirm] = useState<UndoConfirmState | null>(null);
  const [clipboard, setClipboard] = useState<ClipboardState | null>(null);
  const previousFiles = useRef<readonly ExplorerFile[]>([]);

  const files = useMemo<ExplorerFile[]>(
    () =>
      listing.items
        .filter((entry) => entry.kind !== "folder")
        .map((entry) => toExplorerFile(entry)),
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
  const selectedSizeBytes = selectedFiles.reduce(
    (sum, file) => sum + file.sizeBytes,
    0,
  );
  const reloadListing = listing.reload;

  // A new folder or sort starts with a clean selection and status line.
  useEffect(() => {
    setSelectedIds([]);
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

  useEffect(
    () => () => setSelection({ count: 0, sizeBytes: 0 }),
    [setSelection],
  );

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
      setToast({ message: describeOperationError(reason), tone: "info" });
    }
  }

  async function performUndo(opId: string) {
    setUndoConfirm(null);
    try {
      await operations.undo(opId);
      reloadListing();
      setToast({ message: "The operation was undone.", tone: "success" });
    } catch (reason) {
      setToast({ message: describeOperationError(reason), tone: "info" });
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
        setToast({ message: describeOperationError(reason), tone: "info" });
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
        setToast({
          message: "An entry with this name already exists.",
          tone: "info",
        });
      } else {
        setToast({ message: describeOperationError(reason), tone: "info" });
      }
    }
  }

  function requestDelete(filesToDelete: readonly ExplorerFile[]) {
    if (filesToDelete.length === 0) {
      return;
    }
    setDeleteFiles(filesToDelete);
  }

  async function performDelete(filesToDelete: readonly ExplorerFile[]) {
    setDeleteFiles(null);
    if (currentRoot === null) {
      return;
    }
    const count = filesToDelete.length;
    try {
      const result = await nexusCall({
        method: "files.delete",
        params: {
          targets: filesToDelete.map((file) =>
            targetOf(currentRoot.root_id, file.id),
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
      setToast({ message: describeOperationError(reason), tone: "info" });
    }
  }

  function copyToClipboard(filesToCopy: readonly ExplorerFile[]) {
    if (currentRoot === null || filesToCopy.length === 0) {
      return;
    }
    setClipboard({
      rootId: currentRoot.root_id,
      files: filesToCopy,
    });
    setToast({
      message: `${filesToCopy.length === 1 ? "1 entry" : `${filesToCopy.length} entries`} ready to paste`,
      tone: "info",
    });
  }

  async function performCopy(
    filesToCopy: readonly ExplorerFile[],
    destRel: string,
    policy: ConflictPolicy | "fail",
  ) {
    if (currentRoot === null) {
      return;
    }
    const names = filesToCopy.map((file) => file.name);
    const run = (next: ConflictPolicy | "fail") =>
      performCopy(filesToCopy, destRel, next);
    try {
      const result = await nexusCall({
        method: "files.copy",
        params: {
          targets: filesToCopy.map((file) =>
            targetOf(currentRoot.root_id, file.id),
          ),
          target_dir: targetOf(currentRoot.root_id, destRel),
          conflict: policy,
        },
      });
      const count = filesToCopy.length;
      await afterOperation(
        result,
        `Copied ${count === 1 ? "1 entry" : `${count} entries`}`,
      );
    } catch (reason) {
      if (isAlreadyExists(reason)) {
        openConflict(names, true, run);
      } else {
        setToast({ message: describeOperationError(reason), tone: "info" });
      }
    }
  }

  async function pasteClipboard() {
    if (clipboard === null) {
      setToast({ message: "Copy a file first (Ctrl+C).", tone: "info" });
      return;
    }
    if (currentRoot === null || clipboard.rootId !== currentRoot.root_id) {
      setToast({
        message: "Copying is only possible within the same storage area.",
        tone: "info",
      });
      return;
    }
    // The copied entries may live in another folder of the same root; the core reports
    // NOT_FOUND if one of them is gone by now.
    const sources = clipboard.files;
    if (sources.length > 1) {
      await previewThen(
        async () => {
          const result = await nexusCall({
            method: "files.copy",
            params: {
              targets: sources.map((file) =>
                targetOf(currentRoot.root_id, file.id),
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
          names: sources.map((file) => file.name),
          run: (policy) => void performCopy(sources, relPath, policy),
        },
      );
      return;
    }
    await performCopy(sources, relPath, "fail");
  }

  async function performMove(
    filesToMove: readonly ExplorerFile[],
    destRel: string,
    policy: ConflictPolicy | "fail",
  ) {
    if (currentRoot === null) {
      return;
    }
    const names = filesToMove.map((file) => file.name);
    const run = (next: ConflictPolicy | "fail") =>
      performMove(filesToMove, destRel, next);
    try {
      const result = await nexusCall({
        method: "files.move",
        params: {
          targets: filesToMove.map((file) =>
            targetOf(currentRoot.root_id, file.id),
          ),
          target_dir: targetOf(currentRoot.root_id, destRel),
          conflict: policy,
        },
      });
      const count = filesToMove.length;
      await afterOperation(
        result,
        `Moved ${count === 1 ? "1 entry" : `${count} entries`} to “${destRel.length === 0 ? currentRoot.display_name : baseName(destRel)}”`,
      );
    } catch (reason) {
      if (isAlreadyExists(reason)) {
        openConflict(names, true, run);
      } else {
        setToast({ message: describeOperationError(reason), tone: "info" });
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
          setToast({
            message:
              "An entry with this name already exists. Choose the entries again.",
            tone: "info",
          });
        }
      } else {
        setToast({ message: describeOperationError(reason), tone: "info" });
      }
    }
  }

  function openMoveFor(filesToMove: readonly ExplorerFile[]) {
    if (filesToMove.length === 0) {
      return;
    }
    setMoveFiles(filesToMove);
  }

  async function moveToFolder(
    filesToMove: readonly ExplorerFile[],
    destRel: string,
  ) {
    setMoveFiles(null);
    if (filesToMove.length < 2) {
      await performMove(filesToMove, destRel, "fail");
      return;
    }
    await previewThen(
      async () => {
        const result = await nexusCall({
          method: "files.move",
          params: {
            targets: filesToMove.map((file) =>
              targetOf(currentRoot!.root_id, file.id),
            ),
            target_dir: targetOf(currentRoot!.root_id, destRel),
            conflict: "fail",
            dry_run: true,
          },
        });
        return result.summary;
      },
      `Move ${filesToMove.length} entries?`,
      () => void performMove(filesToMove, destRel, "fail"),
      {
        names: filesToMove.map((file) => file.name),
        run: (policy) => void performMove(filesToMove, destRel, policy),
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
        if (selectedFiles.length !== 1) {
          setToast({ message: "Select one file to rename.", tone: "info" });
          return;
        }
        event.preventDefault();
        beginRename(selectedFiles[0]!);
        return;
      }
      if (event.key === "Delete") {
        if (selectedFiles.length === 0) {
          return;
        }
        event.preventDefault();
        requestDelete(selectedFiles);
        return;
      }
      if (ctrl && !event.shiftKey && key === "c") {
        if (selectedFiles.length === 0) {
          return;
        }
        event.preventDefault();
        copyToClipboard(selectedFiles);
        return;
      }
      if (ctrl && !event.shiftKey && key === "v") {
        event.preventDefault();
        void pasteClipboard();
        return;
      }
      if (ctrl && event.shiftKey && key === "m") {
        if (selectedFiles.length === 0) {
          return;
        }
        event.preventDefault();
        openMoveFor(selectedFiles);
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
        className="min-w-0 flex-1 overflow-y-auto px-7 py-6"
        onScroll={handleScroll}
      >
        <div className="flex items-start gap-4">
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
          <p className="m-0 text-base text-text-placeholder">
            No subfolders in this folder.
          </p>
        ) : (
          <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
            {folderCards.map((folder) => (
              <FolderCard
                key={folder.id}
                folder={folder}
                onOpen={(target) => openFolder(currentRoot.root_id, target.id)}
                onContextMenu={(target, event) =>
                  setMenu({
                    kind: "folder",
                    folderId: target.id,
                    x: event.clientX,
                    y: event.clientY,
                  })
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
            onSelectionChange={handleSelection}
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
            menu.kind === "file" ? () => copyToClipboard(menuFiles) : undefined
          }
          onMove={
            menu.kind === "file" ? () => openMoveFor(menuFiles) : undefined
          }
          onDelete={
            menu.kind === "file" ? () => requestDelete(menuFiles) : undefined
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
