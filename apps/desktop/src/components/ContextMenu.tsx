import { useEffect } from "react";
import {
  AppWindow,
  Bot,
  Copy,
  FolderInput,
  FolderOpen,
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
  /** Opens the tag picker for the file (S4-07). */
  readonly onAddTag?: () => void;
  /** Opens the folder (S4-07). */
  readonly onOpen?: () => void;
  /** Pins the folder to Home and the sidebar (S4-07). */
  readonly onPin?: () => void;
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
 * Actions that need the file engine only report "available in a later version" through the
 * caller; the folder color changes the local demo card immediately.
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
  onPin,
  onOpen,
}: ContextMenuProps) {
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
        role="menu"
        aria-label={kind === "file" ? "File actions" : "Folder actions"}
        style={{ left: x, top: y }}
        className="fixed z-50 w-60 rounded-xl border border-border-default bg-surface-panel p-1.5 shadow-popover"
      >
        {kind === "file" ? (
          <>
            {fileItems.slice(0, 4).map((item) => (
              <MenuItemButton key={item.label} item={item} onSelect={onAction} onClose={onClose} />
            ))}
            <div className="my-1 h-px bg-border-subtle" />
            {fileItems.slice(4, 7).map((item) => (
              <MenuItemButton key={item.label} item={item} onSelect={onAction} onClose={onClose} />
            ))}
            <MenuItemButton
              item={fileItems[7]!}
              onSelect={onAddTag ?? onAction}
              onClose={onClose}
            />
            {fileItems.slice(8, 10).map((item) => (
              <MenuItemButton key={item.label} item={item} onSelect={onAction} onClose={onClose} />
            ))}
            <div className="my-1 h-px bg-border-subtle" />
            <MenuItemButton item={fileItems[10]!} onSelect={onAction} onClose={onClose} />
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
  onSelect: (label: string) => void;
  onClose: () => void;
}) {
  const Icon = item.icon;
  return (
    <button
      type="button"
      role="menuitem"
      onClick={() => {
        onSelect(item.label);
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
