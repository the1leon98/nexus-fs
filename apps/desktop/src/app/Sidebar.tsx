import type { ReactNode } from "react";
import { ChevronDown, Cloud, Folder, HardDrive, Plus, Server } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import {
  demoFavorites,
  demoFolderTree,
  demoStorageAreas,
  demoTags,
  demoWorkspaceName,
  type FolderColor,
  type FolderTreeNode,
  type StorageArea,
  type TagColor,
} from "../demo/demoData";

const storageIcons: Record<StorageArea["kind"], LucideIcon> = {
  drive: HardDrive,
  network: Server,
  cloud: Cloud,
};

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
 * Sidebar with storage areas, favorites, folder tree and tags (UI_SPEC.md 3.2).
 * All values are static demo data; clicking a row opens the Explorer shell.
 */
export function Sidebar({ onOpenExplorer }: SidebarProps) {
  return (
    <aside
      aria-label="Sidebar"
      className="flex w-sidebar flex-none flex-col border-r border-border-subtle bg-bg-sidebar"
    >
      <div className="flex h-sidebar-header flex-none items-center gap-2 border-b border-border-subtle pl-4 pr-3">
        <span className="flex-1 truncate text-lg font-semibold">{demoWorkspaceName}</span>
        <button
          type="button"
          aria-label="New storage area"
          aria-disabled="true"
          title="New storage area (available in a later version)"
          className="flex h-7 w-7 cursor-default items-center justify-center rounded-md border-0 bg-transparent text-text-subtle"
        >
          <Plus size={16} strokeWidth={1.75} aria-hidden="true" />
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-[18px] overflow-y-auto px-2.5 pb-4 pt-3.5">
        <Section label="Storage">
          {demoStorageAreas.map((area) => {
            const Icon = storageIcons[area.kind];
            return (
              <Row key={area.id} current={area.current} onClick={onOpenExplorer}>
                <Icon size={16} strokeWidth={1.75} className="flex-none" aria-hidden="true" />
                <span className="min-w-0 flex-1 truncate">{area.name}</span>
                <span className="text-sm text-text-placeholder">{area.detail}</span>
              </Row>
            );
          })}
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
