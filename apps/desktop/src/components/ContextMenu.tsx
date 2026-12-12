import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  AppWindow,
  Bot,
  Copy,
  FolderInput,
  FolderOpen,
  FolderPlus,
  History,
  Info,
  Pencil,
  Pin,
  Sparkles,
  Tag,
  Trash2,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { FolderColor } from "../demo/demoData";

interface ContextMenuProps {
  readonly kind: "file" | "folder";
  readonly x: number;
  readonly y: number;
  readonly folderColor?: FolderColor;
  readonly onClose: () => void;
  /** Called for actions that have no backend yet; the caller shows a toast. */
  readonly onAction: (label: string) => void;
  readonly onFolderColor?: (color: FolderColor) => void;
  readonly onAddTag?: () => void;
  /** Adds the file to one of the user's projects (S5-11). */
  readonly onAddToProject?: () => void;
  readonly onOpen?: () => void;
  readonly onPin?: () => void;
  /** Renames the file inline (F2). */
  readonly onRename?: () => void;
  /** Puts the file on the internal clipboard (Ctrl+C). */
  readonly onCopy?: () => void;
  /** Opens the folder picker (Ctrl+Shift+M). */
  readonly onMove?: () => void;
  /** Asks for confirmation before moving the file to the recycle bin (Del). */
  readonly onDelete?: () => void;
  /** Jumps to Activity with this entry in mind. */
  readonly onShowHistory?: () => void;
}

interface MenuItem {
  readonly label: string;
  readonly icon: LucideIcon;
  readonly shortcut?: string;
  readonly danger?: boolean;
}

const fileItems: readonly MenuItem[] = [
  { label: "Open", icon: FolderOpen, shortcut: "Enter" },
  { label: "Open with…", icon: AppWindow },
  { label: "Add to AI context", icon: Sparkles },
  { label: "Share with agent…", icon: Bot },
  { label: "Rename", icon: Pencil, shortcut: "F2" },
  { label: "Copy", icon: Copy, shortcut: "Ctrl C" },
  { label: "Move to…", icon: FolderInput, shortcut: "Ctrl Shift M" },
  { label: "Add tag", icon: Tag },
  { label: "Add to project", icon: FolderPlus },
  { label: "Show history", icon: History },
  { label: "Properties", icon: Info, shortcut: "Alt Enter" },
  { label: "Delete", icon: Trash2, shortcut: "Del", danger: true },
];

const folderColorOptions: readonly { color: FolderColor; label: string; tone: string }[] = [
  { color: "grey", label: "Grey", tone: "bg-folder-grey-tab" },
  { color: "red", label: "Red", tone: "bg-folder-red-tab" },
  { color: "blue", label: "Blue", tone: "bg-folder-blue-tab" },
  { color: "green", label: "Green", tone: "bg-folder-green-tab" },
  { color: "yellow", label: "Yellow", tone: "bg-folder-yellow-tab" },
];

/**
 * Context menu for files and folder cards (UI_SPEC.md 3.8).
 *
 * Rename, Copy, Move to… and Delete run the real file actions (S5-10). Entries that belong to a
 * later sprint still report “available in a later version” through the caller.
 */
export function ContextMenu({
  kind,
  x,
  y,
  folderColor,
  onClose,
  onAction,
  onFolderColor,
  onAddTag,
  onAddToProject,
  onPin,
  onOpen,
  onRename,
  onCopy,
  onMove,
  onDelete,
  onShowHistory,
}: ContextMenuProps) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [position, setPosition] = useState({ left: x, top: y });

  // Keep the whole menu inside the window. A menu opened near the bottom edge turns upwards,
  // like the reference does (UI_SPEC.md 3.8).
  useLayoutEffect(() => {
    const element = menuRef.current;
    if (element === null) {
      return;
    }
    const rect = element.getBoundingClientRect();
    const margin = 8;
    setPosition({
      left: Math.max(margin, Math.min(x, window.innerWidth - rect.width - margin)),
      top: Math.max(margin, Math.min(y, window.innerHeight - rect.height - margin)),
    });
  }, [kind, x, y]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  function handlerFor(label: string): (() => void) | undefined {
    switch (label) {
      case "Open":
        return onOpen;
      case "Rename":
        return onRename;
      case "Copy":
        return onCopy;
      case "Move to…":
        return onMove;
      case "Delete":
        return onDelete;
      case "Add tag":
        return onAddTag;
      case "Add to project":
        return onAddToProject;
      case "Show history":
        return onShowHistory;
      default:
        return undefined;
    }
  }

  function renderItem(item: MenuItem) {
    const handler = handlerFor(item.label);
    return (
      <MenuItemButton
        key={item.label}
        item={item}
        onSelect={handler ?? (() => onAction(item.label))}
        onClose={onClose}
      />
    );
  }

  return (
    <>
      <div
        aria-hidden="true"
        className="fixed inset-0 z-40"
        onClick={onClose}
        onContextMenu={(event) => {
          event.preventDefault();
          onClose();
        }}
      />
      <div
        ref={menuRef}
        role="menu"
        aria-label={kind === "file" ? "File actions" : "Folder actions"}
        style={{ left: position.left, top: position.top }}
        className="fixed z-50 w-60 rounded-xl border border-border-default bg-surface-panel p-1.5 shadow-popover"
      >
        {kind === "file" ? (
          <>
            {fileItems.slice(0, 4).map(renderItem)}
            <div className="my-1 h-px bg-border-subtle" />
            {fileItems.slice(4, 7).map(renderItem)}
            {fileItems.slice(7, 8).map(renderItem)}
            {fileItems.slice(8, 10).map(renderItem)}
            <div className="my-1 h-px bg-border-subtle" />
            {fileItems.slice(10).map(renderItem)}
          </>
        ) : (
          <>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                if (onOpen) {
                  onOpen();
                } else {
                  onAction("Open");
                }
                onClose();
              }}
              className="flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-base text-text-secondary hover:bg-surface-menu-hover hover:text-text-primary"
            >
              <FolderOpen size={15} strokeWidth={1.75} aria-hidden="true" />
              <span className="flex-1">Open</span>
              <span className="text-sm text-text-placeholder">Enter</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                if (onPin) {
                  onPin();
                } else {
                  onAction("Pin to Home");
                }
                onClose();
              }}
              className="flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-base text-text-secondary hover:bg-surface-menu-hover hover:text-text-primary"
            >
              <Pin size={15} strokeWidth={1.75} aria-hidden="true" />
              <span className="flex-1">Pin to Home</span>
            </button>
            <div className="my-1 h-px bg-border-subtle" />
            <div className="px-2.5 pb-1 pt-1 text-sm text-text-placeholder">Folder color</div>
            <div className="flex items-center gap-2 px-2.5 pb-1.5 pt-1">
              {folderColorOptions.map((option) => (
                <button
                  key={option.color}
                  type="button"
                  aria-label={`Folder color ${option.label}`}
                  aria-pressed={folderColor === option.color}
                  onClick={() => {
                    onFolderColor?.(option.color);
                    onClose();
                  }}
                  className={`h-6 w-6 rounded-full border-2 ${option.tone} ${
                    folderColor === option.color
                      ? "border-text-primary"
                      : "border-transparent hover:border-border-strong"
                  }`}
                />
              ))}
            </div>
          </>
        )}
      </div>
    </>
  );
}

function MenuItemButton({
  item,
  onSelect,
  onClose,
}: {
  item: MenuItem;
  onSelect: () => void;
  onClose: () => void;
}) {
  const Icon = item.icon;
  return (
    <button
      type="button"
      role="menuitem"
      onClick={() => {
        onSelect();
        onClose();
      }}
      className={`flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-base ${
        item.danger
          ? "text-text-danger hover:bg-surface-danger-hover"
          : "text-text-secondary hover:bg-surface-menu-hover hover:text-text-primary"
      }`}
    >
      <Icon size={15} strokeWidth={1.75} aria-hidden="true" />
      <span className="flex-1">{item.label}</span>
      {item.shortcut ? (
        <span className="text-sm text-text-placeholder">{item.shortcut}</span>
      ) : null}
    </button>
  );
}
