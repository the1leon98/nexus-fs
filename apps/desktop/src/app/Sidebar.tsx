import { showHidden } from "../lib/visibleText";
import { useRef, useState } from "react";
import type { KeyboardEvent, ReactNode } from "react";
import { ChevronDown, Folder, HardDrive, Plus, X } from "lucide-react";
import type {
  FileEntryDto,
  RootDto,
  TagDto,
  UiColor,
} from "../generated/protocol";
import type { FolderColor } from "../demo/demoData";
import { formatBytes } from "../lib/fileList";
import { useFolderTree } from "../data/useFolderTree";
import { useProjects } from "../data/useProjects";
import { useOperations } from "../data/useOperations";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { PromptDialog } from "../components/PromptDialog";
import { useUiData } from "./uiData";
import { useWorkspace } from "./workspace";

const folderTone: Record<FolderColor, string> = {
  grey: "text-text-subtle",
  red: "text-folder-red-tab brightness-200",
  blue: "text-folder-blue-tab brightness-200",
  green: "text-folder-green-tab brightness-200",
  yellow: "text-folder-yellow-tab brightness-200",
};

interface SidebarProps {
  readonly onOpenExplorer: () => void;
  readonly onOpenTag: (tag: TagDto) => void;
  readonly onOpenProject: (projectId: string) => void;
}

/**
 * Sidebar with real storage areas, favorites, folder tree and tags (UI_SPEC.md 3.2).
 *
 * Favorites are pinned entries with placement `sidebar` or `both`; the tree loads a folder's
 * subfolders when it is expanded; tags open the Search page filtered by the tag.
 */
export function Sidebar({
  onOpenExplorer,
  onOpenTag,
  onOpenProject,
}: SidebarProps) {
  const {
    roots,
    rootsLoading,
    rootsError,
    currentRoot,
    relPath,
    openRoot,
    openFolder,
    addRootFromDialog,
    createManagedFolder,
    setAddFoldersOpen,
    removeStorageArea,
    actionError,
    clearActionError,
  } = useWorkspace();
  const ui = useUiData();
  const operations = useOperations();
  // Both counters only grow, so their sum changes whenever pins, colours or files change.
  const tree = useFolderTree(
    currentRoot?.root_id ?? null,
    relPath,
    ui.revision + operations.revision,
  );
  const projects = useProjects();
  const [projectPrompt, setProjectPrompt] = useState(false);
  const [removing, setRemoving] = useState<RootDto | null>(null);

  const favorites = ui.pins.filter(
    (pin) => pin.kind === "folder" && pin.placement !== "home",
  );
  const rootChildren = tree.childrenOf("");

  function openStorage(rootId: string) {
    openRoot(rootId);
    onOpenExplorer();
  }

  function openTreeFolder(entry: FileEntryDto) {
    if (currentRoot === null) {
      return;
    }
    openFolder(currentRoot.root_id, entry.rel_path);
    onOpenExplorer();
  }

  return (
    <aside
      aria-label="Sidebar"
      className="flex w-sidebar flex-none flex-col border-r border-border-subtle bg-bg-sidebar"
    >
      <div className="flex h-sidebar-header flex-none items-center gap-2 border-b border-border-subtle pl-4 pr-3">
        <span className="flex-1 truncate text-lg font-semibold">Workspace</span>
        <button
          type="button"
          aria-label="Add storage area"
          title="Add storage area"
          onClick={() => setAddFoldersOpen(true)}
          className="flex h-7 w-7 items-center justify-center rounded-md border-0 bg-transparent text-text-subtle hover:bg-surface-hover hover:text-text-primary"
        >
          <Plus size={16} strokeWidth={1.75} aria-hidden="true" />
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-[18px] overflow-y-auto px-2.5 pb-4 pt-3.5">
        <Section label="Storage">
          {rootsLoading && roots.length === 0 ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              Loading storage…
            </p>
          ) : roots.length === 0 ? (
            <div className="flex flex-col gap-2 rounded-lg border border-dashed border-border-strong px-2.5 py-3">
              <p className="m-0 text-sm text-text-placeholder">
                Add a folder to get started.
              </p>
              <button
                type="button"
                onClick={() => setAddFoldersOpen(true)}
                className="flex h-8 items-center justify-center gap-1.5 rounded-md border border-border-strong bg-surface-input text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                <HardDrive size={14} strokeWidth={2} aria-hidden="true" />
                Add Windows folders
              </button>
              <button
                type="button"
                onClick={() => void addRootFromDialog()}
                className="flex h-8 items-center justify-center gap-1.5 rounded-md border border-border-strong bg-surface-input text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                <Plus size={14} strokeWidth={2} aria-hidden="true" />
                Add folder
              </button>
              <button
                type="button"
                onClick={() => void createManagedFolder()}
                className="flex h-8 items-center justify-center rounded-md border border-border-default bg-surface-panel text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                Create NEXUS folder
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
                <div
                  key={root.root_id}
                  className="group relative flex flex-col"
                  onContextMenu={(event) => {
                    event.preventDefault();
                    setRemoving(root);
                  }}
                >
                  <Row
                    current={root.root_id === currentRoot?.root_id}
                    onClick={() => openStorage(root.root_id)}
                  >
                    <HardDrive
                      size={16}
                      strokeWidth={1.75}
                      className="flex-none"
                      aria-hidden="true"
                    />
                    <span
                      className="min-w-0 flex-1 truncate"
                      title={showHidden(root.path)}
                    >
                      {showHidden(root.display_name)}
                    </span>
                    <span className="text-sm text-text-placeholder">
                      {detail}
                    </span>
                  </Row>
                  <button
                    type="button"
                    aria-label={`Remove ${root.display_name} from NEXUS`}
                    title="Remove from NEXUS (files stay)"
                    onClick={() => setRemoving(root)}
                    className="absolute right-1 top-1 flex h-6 w-6 items-center justify-center rounded-md border-0 bg-surface-hover-strong text-text-subtle opacity-0 hover:text-text-primary focus-visible:opacity-100 group-hover:opacity-100"
                  >
                    <X size={14} strokeWidth={1.75} aria-hidden="true" />
                  </button>
                </div>
              );
            })
          )}
          {rootsError === null ? null : (
            <p role="alert" className="m-0 px-2 py-1 text-sm text-text-danger">
              {rootsError}
            </p>
          )}
          {actionError === null ? null : (
            <div
              role="alert"
              className="flex items-start gap-1 px-2 py-1 text-sm text-text-danger"
            >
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
          {favorites.length === 0 ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              Pin a folder to see it here.
            </p>
          ) : (
            favorites.map((pin) => (
              <Row
                key={`${pin.root_id}\u0000${pin.rel_path}`}
                onClick={() => {
                  openFolder(pin.root_id, pin.rel_path);
                  onOpenExplorer();
                }}
              >
                <Folder
                  size={16}
                  strokeWidth={1.6}
                  fill="currentColor"
                  fillOpacity={0.35}
                  className="flex-none text-text-subtle"
                  aria-hidden="true"
                />
                <span className="min-w-0 flex-1 truncate">
                  {showHidden(pin.name)}
                </span>
              </Row>
            ))
          )}
        </Section>

        <Section label="Folders">
          {currentRoot === null ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              Select a storage area.
            </p>
          ) : rootChildren === undefined ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              {tree.loading ? "Loading folders…" : "No subfolders."}
            </p>
          ) : rootChildren.length === 0 ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              No subfolders.
            </p>
          ) : (
            rootChildren.map((entry) => (
              <TreeRow
                key={entry.rel_path}
                entry={entry}
                depth={0}
                tree={tree}
                currentRelPath={relPath}
                onOpen={openTreeFolder}
              />
            ))
          )}
        </Section>

        <Section label="Projects">
          {projects.projects.length === 0 ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              No projects yet.
            </p>
          ) : (
            projects.projects.map((project) => (
              <Row
                key={project.project_id}
                onClick={() => onOpenProject(project.project_id)}
              >
                <Folder
                  size={16}
                  strokeWidth={1.6}
                  className="flex-none"
                  aria-hidden="true"
                />
                <span className="min-w-0 flex-1 truncate">{project.name}</span>
                <span className="text-sm text-text-placeholder">
                  {project.files.length}
                </span>
              </Row>
            ))
          )}
          <button
            type="button"
            aria-label="New project"
            onClick={() => setProjectPrompt(true)}
            className="flex h-8 items-center gap-2 rounded-md px-2 text-left text-sm text-text-placeholder hover:bg-surface-hover hover:text-text-primary"
          >
            <Plus size={14} strokeWidth={2} aria-hidden="true" />
            New project
          </button>
          {projects.error === null ? null : (
            <p role="alert" className="m-0 px-2 py-1 text-sm text-text-danger">
              {projects.error}
            </p>
          )}
        </Section>

        <Section label="Tags">
          {ui.tags.length === 0 ? (
            <p className="px-2 py-1 text-sm text-text-placeholder">
              No tags yet.
            </p>
          ) : (
            ui.tags.map((tag) => (
              <button
                key={tag.tag_id}
                type="button"
                onClick={() => onOpenTag(tag)}
                className="flex h-[30px] items-center gap-2.5 rounded-md px-2 text-left text-text-tertiary hover:bg-surface-hover"
              >
                <span
                  aria-hidden="true"
                  className={`mx-1 block h-2 w-2 rounded-full ${tag.color ? "" : "bg-tag-gray"}`}
                  style={tag.color ? { backgroundColor: tag.color } : undefined}
                />
                <span className="min-w-0 flex-1 truncate">{tag.name}</span>
              </button>
            ))
          )}
          {ui.error === null ? null : (
            <p role="alert" className="m-0 px-2 py-1 text-sm text-text-danger">
              {ui.error}
            </p>
          )}
        </Section>
      </div>

      {removing === null ? null : (
        <ConfirmDialog
          tone="danger"
          title="Remove storage area"
          message={`Remove "${removing.display_name}" from NEXUS? Your files stay in ${removing.path}.`}
          detail="NEXUS forgets the tags, colors, favorites and agent access of this storage area. Earlier changes in it can no longer be undone here."
          confirmLabel="Remove from NEXUS"
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            const rootId = removing.root_id;
            setRemoving(null);
            void removeStorageArea(rootId).then((removed) => {
              if (removed) {
                void ui.reload();
              }
            });
          }}
        />
      )}
      {projectPrompt ? (
        <PromptDialog
          title="New project"
          label="Project name"
          confirmLabel="Create project"
          onCancel={() => setProjectPrompt(false)}
          onConfirm={(name) => {
            void projects
              .create(name)
              .then((project) => {
                setProjectPrompt(false);
                onOpenProject(project.project_id);
              })
              .catch(() => {
                // `projects.error` shows the reason next to the section.
              });
          }}
        />
      ) : null}
    </aside>
  );
}

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section aria-label={label} className="flex flex-col gap-0.5">
      <div className="select-none px-2 pb-1.5 text-md font-medium text-text-placeholder">
        {label}
      </div>
      {children}
    </section>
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

function TreeRow({
  entry,
  depth,
  tree,
  currentRelPath,
  onOpen,
}: {
  entry: FileEntryDto;
  depth: number;
  tree: ReturnType<typeof useFolderTree>;
  currentRelPath: string;
  onOpen: (entry: FileEntryDto) => void;
}) {
  const lineX = 8 + depth * 16 + 5;
  const current = entry.rel_path === currentRelPath;
  const expanded = tree.isExpanded(entry.rel_path);
  const children = tree.childrenOf(entry.rel_path);
  const hasChildren = children === undefined || children.length > 0;
  const count = tree.countOf(entry.rel_path);
  const color = (entry.color ?? "grey") as UiColor;
  const textTone = depth === 0 ? "text-text-secondary" : "text-text-muted";
  const rowRef = useRef<HTMLDivElement | null>(null);

  /** Arrow keys walk the visible rows; Right/Left expand, collapse or move one level. */
  function onTreeKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const row = rowRef.current;
    if (row === null) {
      return;
    }
    const rows = Array.from(
      row
        .closest('section[aria-label="Folders"]')
        ?.querySelectorAll<HTMLElement>("[data-tree-row]") ?? [],
    );
    const index = rows.indexOf(row);

    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      rows[index + (event.key === "ArrowDown" ? 1 : -1)]?.focus();
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      if (!expanded && hasChildren) {
        tree.toggle(entry.rel_path);
        return;
      }
      const prefix = `${entry.rel_path}\\`;
      rows
        .slice(index + 1)
        .find((candidate) => {
          const path = candidate.dataset.treeRow ?? "";
          return (
            path.startsWith(prefix) && !path.slice(prefix.length).includes("\\")
          );
        })
        ?.focus();
      return;
    }
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      if (expanded) {
        tree.toggle(entry.rel_path);
        return;
      }
      const cut = entry.rel_path.lastIndexOf("\\");
      if (cut > 0) {
        const parent = entry.rel_path.slice(0, cut);
        rows.find((candidate) => candidate.dataset.treeRow === parent)?.focus();
      }
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      onOpen(entry);
    }
  }

  return (
    <>
      <div
        ref={rowRef}
        data-tree-row={entry.rel_path}
        tabIndex={0}
        onKeyDown={onTreeKeyDown}
        className={`relative flex h-8 items-center gap-2 rounded-md pr-1.5 ${
          current ? "bg-surface-selected text-text-strong" : textTone
        } hover:bg-surface-menu-hover`}
        style={{ paddingLeft: 8 + depth * 16 }}
      >
        {depth > 0 ? (
          <span
            aria-hidden="true"
            className="absolute bottom-0 top-0 w-px bg-border-strong opacity-60"
            style={{ left: lineX }}
          />
        ) : null}
        {current ? (
          <span
            aria-hidden="true"
            className="absolute -left-2.5 top-2 h-4 w-[3px] rounded-r-2xs bg-accent-default shadow-accent-bar"
          />
        ) : null}
        <button
          type="button"
          aria-label={`${expanded ? "Collapse" : "Expand"} ${entry.name}`}
          aria-expanded={expanded}
          disabled={!hasChildren}
          onClick={() => tree.toggle(entry.rel_path)}
          className="flex h-5 w-4 flex-none items-center justify-center text-text-placeholder disabled:opacity-40"
        >
          <ChevronDown
            size={12}
            strokeWidth={2}
            aria-hidden="true"
            style={{ transform: expanded ? "rotate(0deg)" : "rotate(-90deg)" }}
          />
        </button>
        <button
          type="button"
          onClick={() => onOpen(entry)}
          className="flex min-w-0 flex-1 items-center gap-2 text-left"
        >
          <Folder
            size={16}
            strokeWidth={1.6}
            fill="currentColor"
            fillOpacity={0.35}
            aria-hidden="true"
            className={`flex-none ${folderTone[color as FolderColor]}`}
          />
          <span className="min-w-0 flex-1 truncate">
            {showHidden(entry.name)}
          </span>
          {count === undefined ? null : (
            <span
              className={`flex h-5 min-w-6 items-center justify-center rounded-sm px-1.5 text-xs font-medium ${
                current
                  ? "bg-border-strong text-text-primary"
                  : "bg-surface-hover text-text-faint"
              }`}
            >
              {count}
            </span>
          )}
        </button>
      </div>
      {expanded && children !== undefined
        ? children.map((child) => (
            <TreeRow
              key={child.rel_path}
              entry={child}
              depth={depth + 1}
              tree={tree}
              currentRelPath={currentRelPath}
              onOpen={onOpen}
            />
          ))
        : null}
    </>
  );
}
