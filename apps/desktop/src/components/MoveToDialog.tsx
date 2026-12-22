import { showHidden } from "../lib/visibleText";
import { useEffect, useMemo, useState } from "react";
import { ChevronRight, Folder, FolderInput } from "lucide-react";
import { nexusCall } from "../lib/nexus";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "./Dialog";

interface FolderRow {
  readonly relPath: string;
  readonly name: string;
  readonly depth: number;
}

interface MoveToDialogProps {
  readonly rootId: string;
  readonly rootName: string;
  readonly currentRelPath: string;
  readonly count: number;
  readonly onConfirm: (relPath: string) => void;
  readonly onCancel: () => void;
}

/** How many folders the picker asks the core about before it stops. */
const MAX_FOLDERS = 400;

/**
 * Folder picker for “Move to…” (Ctrl+Shift+M, UI_SPEC.md 5).
 *
 * Lists the folders of the current storage area breadth-first. A folder that cannot be read is
 * skipped; the picker never invents a target.
 */
export function MoveToDialog({
  rootId,
  rootName,
  currentRelPath,
  count,
  onConfirm,
  onCancel,
}: MoveToDialogProps) {
  const [folders, setFolders] = useState<readonly FolderRow[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    async function load() {
      setLoading(true);
      const rows: FolderRow[] = [{ relPath: "", name: rootName, depth: 0 }];
      const queue: FolderRow[] = [{ relPath: "", name: rootName, depth: 0 }];
      let truncated = false;
      while (queue.length > 0 && rows.length < MAX_FOLDERS) {
        const folder = queue.shift()!;
        try {
          const result = await nexusCall({
            method: "files.list",
            params: {
              root_id: rootId,
              rel_path: folder.relPath,
              filter: { kind: "folder" },
              sort: "name",
              order: "asc",
              limit: 1000,
            },
          });
          for (const entry of result.items) {
            const row: FolderRow = {
              relPath: entry.rel_path,
              name: entry.name,
              depth: folder.depth + 1,
            };
            rows.push(row);
            queue.push(row);
            if (rows.length >= MAX_FOLDERS) {
              truncated = true;
              break;
            }
          }
        } catch {
          // An unreadable folder is skipped; the rest of the tree stays usable.
        }
      }
      if (!active) {
        return;
      }
      setFolders(rows);
      setError(truncated ? `Only the first ${MAX_FOLDERS} folders are shown.` : null);
      setLoading(false);
    }
    void load();
    return () => {
      active = false;
    };
  }, [rootId, rootName]);

  const target = useMemo(
    () => folders.find((folder) => folder.relPath === selected) ?? null,
    [folders, selected],
  );
  const sameFolder = target !== null && target.relPath === currentRelPath;

  return (
    <Dialog
      wide
      title="Move to folder"
      description={`${count} ${count === 1 ? "entry" : "entries"} in ${rootName}`}
      onClose={onCancel}
      footer={
        <>
          <button type="button" onClick={onCancel} className={dialogSecondaryClass}>
            Cancel
          </button>
          <button
            type="button"
            disabled={target === null || sameFolder}
            onClick={() => {
              if (target !== null && !sameFolder) {
                onConfirm(target.relPath);
              }
            }}
            className={dialogPrimaryClass}
          >
            <FolderInput size={14} strokeWidth={1.75} aria-hidden="true" />
            Move here
          </button>
        </>
      }
    >
      <div
        role="listbox"
        aria-label="Target folder"
        className="flex max-h-72 flex-col gap-0.5 overflow-y-auto"
      >
        {loading ? (
          <p className="m-0 px-2 py-3 text-base text-text-placeholder">
            Loading folders…
          </p>
        ) : (
          folders.map((folder) => {
            const active = folder.relPath === selected;
            const disabled = folder.relPath === currentRelPath;
            return (
              <button
                key={folder.relPath}
                type="button"
                role="option"
                aria-selected={active}
                disabled={disabled}
                title={disabled ? "This is the current folder" : folder.relPath}
                onClick={() => setSelected(folder.relPath)}
                style={{ paddingLeft: `${8 + folder.depth * 16}px` }}
                className={`flex h-8 w-full items-center gap-2 rounded-md pr-2 text-left text-base ${
                  active
                    ? "bg-surface-selected text-text-primary"
                    : "text-text-secondary hover:bg-surface-hover"
                } disabled:cursor-not-allowed disabled:text-text-placeholder`}
              >
                {folder.depth === 0 ? (
                  <Folder size={14} strokeWidth={1.75} aria-hidden="true" />
                ) : (
                  <ChevronRight
                    size={12}
                    strokeWidth={2}
                    aria-hidden="true"
                    className="flex-none text-text-placeholder"
                  />
                )}
                <span className="min-w-0 truncate">{showHidden(folder.name)}</span>
                {disabled ? (
                  <span className="ml-auto text-sm text-text-placeholder">
                    current
                  </span>
                ) : null}
              </button>
            );
          })
        )}
      </div>
      {error === null ? null : (
        <p className="mb-0 mt-2 text-sm text-text-subtle">{error}</p>
      )}
    </Dialog>
  );
}
