import { showHidden } from "../lib/visibleText";
import { useEffect, useMemo, useState } from "react";
import { ChevronUp, Folder, Plus } from "lucide-react";
import type {
  AiContextFileRef,
  FileEntryDto,
  RootDto,
} from "../generated/protocol";
import { describeError } from "../lib/errors";
import { fileIconSrc, formatBytes } from "../lib/fileList";
import { fileTypeInfo } from "../lib/fileRows";
import { contextFileKey } from "../lib/ai";
import { nexusCall } from "../lib/nexus";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "./Dialog";

interface FilePickerDialogProps {
  readonly roots: readonly RootDto[];
  readonly existing: readonly AiContextFileRef[];
  readonly onAdd: (files: readonly AiContextFileRef[]) => void;
  readonly onClose: () => void;
}

function parentPath(relPath: string): string {
  const cut = relPath.lastIndexOf("\\");
  return cut < 0 ? "" : relPath.slice(0, cut);
}

/**
 * File picker for the AI Workspace context (UI_SPEC.md 4.4).
 *
 * It browses the configured storage areas through `files.list`; folders open in place and files
 * are checked before they are added to the context. Nothing is read until `ai.prepare_context`.
 */
export function FilePickerDialog({
  roots,
  existing,
  onAdd,
  onClose,
}: FilePickerDialogProps) {
  const [rootId, setRootId] = useState(roots[0]?.root_id ?? "");
  const [relPath, setRelPath] = useState("");
  const [items, setItems] = useState<readonly FileEntryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<readonly AiContextFileRef[]>([]);

  const existingKeys = useMemo(
    () => new Set(existing.map(contextFileKey)),
    [existing],
  );
  const selectedKeys = useMemo(
    () => new Set(selected.map(contextFileKey)),
    [selected],
  );
  const currentRoot = roots.find((root) => root.root_id === rootId) ?? null;

  useEffect(() => {
    if (roots.length === 0) {
      setLoading(false);
      return;
    }
    if (!roots.some((root) => root.root_id === rootId)) {
      setRootId(roots[0]!.root_id);
      setRelPath("");
    }
  }, [rootId, roots]);

  useEffect(() => {
    if (rootId.length === 0) {
      return;
    }
    let active = true;
    setLoading(true);
    void nexusCall({
      method: "files.list",
      params: {
        root_id: rootId,
        rel_path: relPath,
        sort: "name",
        order: "asc",
        limit: 1000,
      },
    })
      .then((result) => {
        if (!active) {
          return;
        }
        setItems(result.items);
        setError(null);
      })
      .catch((reason: unknown) => {
        if (active) {
          setItems([]);
          setError(describeError(reason));
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [relPath, rootId]);

  const folders = items.filter((entry) => entry.kind === "folder");
  const files = items.filter((entry) => entry.kind !== "folder");

  function openRoot(nextRootId: string) {
    setRootId(nextRootId);
    setRelPath("");
  }

  function toggleFile(entry: FileEntryDto) {
    const ref: AiContextFileRef = { root_id: rootId, path: entry.rel_path };
    const key = contextFileKey(ref);
    if (existingKeys.has(key)) {
      return;
    }
    setSelected((current) =>
      current.some((item) => contextFileKey(item) === key)
        ? current.filter((item) => contextFileKey(item) !== key)
        : [...current, ref],
    );
  }

  const crumbs = relPath.length === 0 ? [] : relPath.split("\\").filter(Boolean);

  return (
    <Dialog
      wide
      title="Add files to context"
      description="Choose files from your storage areas. You will see what would be sent before anything happens."
      onClose={onClose}
      footer={
        <>
          <button type="button" onClick={onClose} className={dialogSecondaryClass}>
            Cancel
          </button>
          <button
            type="button"
            disabled={selected.length === 0}
            onClick={() => {
              onAdd(selected);
              onClose();
            }}
            className={dialogPrimaryClass}
          >
            <Plus size={14} strokeWidth={1.75} aria-hidden="true" />
            {selected.length === 0
              ? "Add files"
              : `Add ${selected.length} ${selected.length === 1 ? "file" : "files"}`}
          </button>
        </>
      }
    >
      {roots.length === 0 ? (
        <p className="m-0 text-base text-text-subtle">
          No storage area yet. Add one first, then choose files here.
        </p>
      ) : (
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <label className="flex items-center gap-2 text-sm text-text-faint">
              Storage area
              <select
                aria-label="Storage area"
                value={rootId}
                onChange={(event) => openRoot(event.target.value)}
                className="h-8 rounded-lg border border-border-strong bg-surface-input px-2 text-base text-text-primary outline-none focus-visible:border-focus-ring"
              >
                {roots.map((root) => (
                  <option key={root.root_id} value={root.root_id}>
                    {root.display_name}
                  </option>
                ))}
              </select>
            </label>
            {relPath.length > 0 ? (
              <button
                type="button"
                onClick={() => setRelPath(parentPath(relPath))}
                className={dialogSecondaryClass}
              >
                <ChevronUp size={14} strokeWidth={1.75} aria-hidden="true" />
                Up
              </button>
            ) : null}
            <span className="flex min-w-0 flex-1 items-center gap-1 truncate text-sm text-text-faint">
              {currentRoot?.display_name}
              {crumbs.map((crumb, index) => (
                <span key={`${crumb}-${index}`} className="truncate">
                  {" "}
                  › {crumb}
                </span>
              ))}
            </span>
          </div>

          <div
            role="list"
            aria-label="Files to add"
            className="flex max-h-72 min-h-[12rem] flex-col gap-0.5 overflow-y-auto rounded-lg border border-border-default bg-surface-input p-1.5"
          >
            {loading ? (
              <p className="m-0 px-2 py-3 text-base text-text-placeholder">
                Loading files…
              </p>
            ) : error !== null ? (
              <p role="alert" className="m-0 px-2 py-3 text-sm text-text-danger">
                {error}
              </p>
            ) : folders.length === 0 && files.length === 0 ? (
              <p className="m-0 px-2 py-3 text-base text-text-placeholder">
                This folder is empty.
              </p>
            ) : (
              <>
                {folders.map((folder) => (
                  <button
                    key={folder.rel_path}
                    type="button"
                    onClick={() => setRelPath(folder.rel_path)}
                    className="flex h-8 w-full items-center gap-2 rounded-md px-2 text-left text-base text-text-secondary hover:bg-surface-hover hover:text-text-primary"
                  >
                    <Folder
                      size={15}
                      strokeWidth={1.75}
                      aria-hidden="true"
                      className="flex-none text-text-faint"
                    />
                    <span className="min-w-0 flex-1 truncate">{showHidden(folder.name)}</span>
                  </button>
                ))}
                {files.map((file) => {
                  const ref: AiContextFileRef = {
                    root_id: rootId,
                    path: file.rel_path,
                  };
                  const key = contextFileKey(ref);
                  const already = existingKeys.has(key);
                  const checked = already || selectedKeys.has(key);
                  const info = fileTypeInfo(file.name);
                  return (
                    <label
                      key={file.rel_path}
                      className={`flex h-8 w-full items-center gap-2 rounded-md px-2 text-base ${
                        already
                          ? "text-text-placeholder"
                          : "cursor-pointer text-text-secondary hover:bg-surface-hover"
                      }`}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        disabled={already}
                        onChange={() => toggleFile(file)}
                        aria-label={file.name}
                      />
                      <img
                        src={fileIconSrc(info.icon)}
                        alt=""
                        aria-hidden="true"
                        className="h-4 w-4 flex-none"
                      />
                      <span className="min-w-0 flex-1 truncate">{showHidden(file.name)}</span>
                      <span className="flex-none text-sm text-text-faint">
                        {already
                          ? "In context"
                          : file.size === null || file.size === undefined
                            ? ""
                            : formatBytes(file.size)}
                      </span>
                    </label>
                  );
                })}
              </>
            )}
          </div>
          {selected.length > 0 ? (
            <p className="m-0 text-sm text-text-faint">
              {selected.length} {selected.length === 1 ? "file" : "files"} selected.
            </p>
          ) : null}
        </div>
      )}
    </Dialog>
  );
}
