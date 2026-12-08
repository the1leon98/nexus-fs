import type { ReactNode } from "react";
import { ChevronDown, Folder, HardDrive, Plus } from "lucide-react";
import {
  demoFavorites,
  demoFolderTree,
  demoTags,
  demoWorkspaceName,
  type FolderColor,
  type FolderTreeNode,
  type TagColor,
} from "../demo/demoData";
import { formatBytes } from "../lib/fileList";
import { useWorkspace } from "./workspace";

const folderTone: Record<FolderColor, string> = {
  grey: "text-text-subtle",
  red: "text-folder-red-tab brightness-200",
  blue: "text-folder-blue-tab brightness-200",
  green: "text-folder-green-tab brightness-200",
  yellow: "text-folder-yellow-tab brightness-200",
};

const tagDot: Record<TagColor, string> = {
  blue: "bg-tag-blue",
  green: "bg-tag-green",
  yellow: "bg-tag-yellow",
  purple: "bg-tag-purple",
  gray: "bg-tag-gray",
  red: "bg-tag-red",
};

interface SidebarProps {
  readonly onOpenExplorer: () => void;
}

/**
 * Sidebar with real storage areas, favorites, folder tree and tags (UI_SPEC.md 3.2).
 *
 * The Storage section comes from `roots.list`; favorites, the folder tree and tags stay demo data
 * until their features arrive. Clicking a storage area opens it in the Explorer.
 */
export function Sidebar({ onOpenExplorer }: SidebarProps) {
  const {
    roots,
    rootsLoading,
    rootsError,
    currentRoot,
    openRoot,
    addRootFromDialog,
    actionError,
    clearActionError,
  } = useWorkspace();

  function openStorage(rootId: string) {
    openRoot(rootId);
    onOpenExplorer();
  }

  return (
    <aside
      aria-label="Sidebar"
      className="flex w-sidebar flex-none flex-col border-r border-border-subtle bg-bg-sidebar"
    >
      <div className="flex h-sidebar-header flex-none items-center gap-2 border-b border-border-subtle pl-4 pr-3">
        <span className="flex-1 truncate text-lg font-semibold">{demoWorkspaceName}</span>
        <button
          type="button"
          aria-label="Add storage area"
          title="Add storage area"
          onClick={() => void addRootFromDialog()}
          className="flex h-7 w-7 items-center justify-center rounded-md border-0 bg-transparent text-text-subtle hover:bg-surface-hover hover:text-text-primary"
        >
          <Plus size={16} strokeWidth={1.75} aria-hidden="true" />
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-[18px] overflow-y-auto px-2.5 pb-4 pt-3.5">
        <Section label="Storage">
          {rootsLoading && roots.length === 0 ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">Loading storage…</p>
          ) : roots.length === 0 ? (
            <div className="flex flex-col gap-2 rounded-lg border border-dashed border-border-strong px-2.5 py-3">
              <p className="m-0 text-sm text-text-placeholder">
                Add a folder to get started.
              </p>
              <button
                type="button"
                onClick={() => void addRootFromDialog()}
                className="flex h-8 items-center justify-center gap-1.5 rounded-md border border-border-strong bg-surface-input text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                <Plus size={14} strokeWidth={2} aria-hidden="true" />
                Add folder
              </button>
            </div>
          ) : (
            roots.map((root) => {
              const detail =
                root.status === "offline"
                  ? "Offline"
                  : root.free_bytes === null || root.free_bytes === undefined
                    ? "—"
                    : `${formatBytes(root.free_bytes)} free`;
              return (
                <Row
                  key={root.root_id}
                  current={root.root_id === currentRoot?.root_id}
                  onClick={() => openStorage(root.root_id)}
                >
                  <HardDrive size={16} strokeWidth={1.75} className="flex-none" aria-hidden="true" />
                  <span className="min-w-0 flex-1 truncate">{root.display_name}</span>
                  <span className="text-sm text-text-placeholder">{detail}</span>
                </Row>
              );
            })
          )}
          {rootsError === null ? null : (
            <p role="alert" className="m-0 px-2 py-1 text-sm text-text-danger">
              {rootsError}
            </p>
          )}
          {actionError === null ? null : (
            <div role="alert" className="flex items-start gap-1 px-2 py-1 text-sm text-text-danger">
              <span className="flex-1">{actionError}</span>
              <button
                type="button"
                onClick={clearActionError}
                className="flex-none text-text-faint hover:text-text-primary"
              >
                Dismiss
              </button>
            </div>
          )}
        </Section>

        <Section label="Favorites">
          {demoFavorites.map((name) => (
            <Row key={name} onClick={onOpenExplorer}>
              <Folder
                size={16}
                strokeWidth={1.6}
                fill="currentColor"
                fillOpacity={0.35}
                className="flex-none text-text-subtle"
                aria-hidden="true"
              />
              <span className="min-w-0 flex-1 truncate">{name}</span>
            </Row>
          ))}
        </Section>

        <Section label="Folders">
          {demoFolderTree.map((node) => (
            <FolderRow key={node.id} node={node} onClick={onOpenExplorer} />
          ))}
        </Section>

        <Section label="Tags">
          {demoTags.map((tag) => (
            <button
              key={tag.id}
              type="button"
              onClick={onOpenExplorer}
              className="flex h-[30px] items-center gap-2.5 rounded-md px-2 text-left text-text-tertiary hover:bg-surface-hover"
            >
              <span
                aria-hidden="true"
                className={`mx-1 block h-2 w-2 rounded-2xs ${tagDot[tag.color]}`}
              />
              <span className="min-w-0 flex-1 truncate">{tag.name}</span>
              <span className="text-sm text-text-placeholder">{tag.count}</span>
            </button>
          ))}
        </Section>
      </div>
    </aside>
  );
}

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5">
      <div className="select-none px-2 pb-1.5 text-md font-medium text-text-placeholder">{label}</div>
      {children}
    </div>
  );
}

function Row({
  children,
  current = false,
  onClick,
}: {
  children: ReactNode;
  current?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex h-8 items-center gap-2.5 rounded-md px-2 text-left ${
        current ? "text-text-primary" : "text-text-tertiary"
      } hover:bg-surface-hover`}
    >
      {children}
    </button>
  );
}

function FolderRow({ node, onClick }: { node: FolderTreeNode; onClick: () => void }) {
  const lineX = 8 + (node.depth - 1) * 16 + 5;
  const textTone =
    node.depth === 0 ? "text-text-secondary" : "text-text-muted";

  return (
    <button
      type="button"
      onClick={onClick}
      className={`relative flex h-8 items-center gap-2 rounded-md pr-1.5 text-left ${
        node.current ? "bg-surface-selected text-text-strong" : textTone
      } hover:bg-surface-menu-hover`}
      style={{ paddingLeft: 8 + node.depth * 16 }}
    >
      {node.depth > 0 ? (
        <span
          aria-hidden="true"
          className="absolute bottom-0 top-0 w-px bg-border-strong opacity-60"
          style={{ left: lineX }}
        />
      ) : null}
      {node.current ? (
        <span
          aria-hidden="true"
          className="absolute -left-2.5 top-2 h-4 w-[3px] rounded-r-2xs bg-accent-default shadow-[0_0_10px_1px_var(--nx-color-accent-glow)]"
        />
      ) : null}
      <ChevronDown
        size={12}
        strokeWidth={2}
        aria-hidden="true"
        className={`flex-none text-text-placeholder ${node.branch ? "" : "invisible"}`}
        style={{ transform: node.expanded ? "rotate(0deg)" : "rotate(-90deg)" }}
      />
      <Folder
        size={16}
        strokeWidth={1.6}
        fill="currentColor"
        fillOpacity={0.35}
        aria-hidden="true"
        className={`flex-none ${folderTone[node.color]}`}
      />
      <span className="min-w-0 flex-1 truncate">{node.name}</span>
      <span
        className={`flex h-5 min-w-6 items-center justify-center rounded-sm px-1.5 text-xs font-medium ${
          node.current ? "bg-border-strong text-text-primary" : "bg-surface-hover text-text-faint"
        }`}
      >
        {node.count}
      </span>
    </button>
  );
}
