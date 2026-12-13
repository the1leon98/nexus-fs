import type { CSSProperties, MouseEvent } from "react";
import type { FolderCardData } from "../demo/demoData";

interface FolderCardProps {
  readonly folder: FolderCardData;
  /** Whether the card is part of the current selection (needed for Ctrl+C, S6-00). */
  readonly selected?: boolean;
  /** Single click selects the card and clears the file selection (like Explorer). */
  readonly onSelect?: (folder: FolderCardData, event: MouseEvent<HTMLElement>) => void;
  /** Double click opens the folder. */
  readonly onOpen?: (folder: FolderCardData) => void;
  readonly onContextMenu?: (folder: FolderCardData, event: MouseEvent<HTMLElement>) => void;
}

/**
 * Glass folder card (UI_SPEC.md 3.5).
 *
 * The graphic is pure CSS built from the `color.folder.*` tokens: a back sheet, two paper
 * sheets with type labels and a translucent glass front. No image is used.
 *
 * A card behaves like a window in Explorer: one click selects it, a double click opens it. Text is
 * not selectable and the second click of a double click does not start a text selection, so
 * double-clicking a card never marks the page (S6-00).
 */
export function FolderCard({
  folder,
  selected = false,
  onSelect,
  onOpen,
  onContextMenu,
}: FolderCardProps) {
  const variables = {
    "--folder-tab": `var(--nx-color-folder-${folder.color}-tab)`,
    "--folder-back": `var(--nx-color-folder-${folder.color}-back)`,
    "--folder-front": `var(--nx-color-folder-${folder.color}-front)`,
  } as CSSProperties;

  return (
    <button
      type="button"
      data-folder-color={folder.color}
      data-folder-id={folder.id}
      aria-selected={selected}
      style={variables}
      onMouseDown={(event) => {
        // The second click of a double click would otherwise select the page text.
        if (event.detail > 1) {
          event.preventDefault();
        }
      }}
      onClick={(event) => {
        // Without a selection handler (Home) a click opens, as before. In the Explorer a click
        // selects and only a double click opens, like in Explorer.
        if (onSelect) {
          onSelect(folder, event);
        } else {
          onOpen?.(folder);
        }
      }}

      onDoubleClick={() => onOpen?.(folder)}
      onContextMenu={(event) => {
        if (onContextMenu) {
          event.preventDefault();
          onContextMenu(folder, event);
        }
      }}
      className={`flex w-full select-none flex-col items-center gap-3 rounded-xl border px-4 pb-4 pt-5 text-center ${
        selected
          ? "border-text-placeholder bg-surface-selected"
          : "border-border-default bg-surface-card hover:border-border-strong hover:bg-surface-hover"
      }`}
    >
      <span aria-hidden="true" className="relative block h-[112px] w-[176px]">
        {/* Back sheet: tab and body in the folder colour. */}
        <span className="absolute left-[26px] top-[4px] h-[22px] w-[70px] rounded-t-md bg-[var(--folder-tab)]" />
        <span
          className="absolute inset-x-[16px] bottom-[8px] top-[20px] rounded-[10px] shadow-md"
          style={{ backgroundImage: "var(--folder-back)" }}
        />
        {/* Two paper sheets with the folder's most common file types. */}
        {folder.labels[0].length > 0 ? (
          <span className="absolute left-[46px] top-[12px] flex h-[46px] w-[40px] -rotate-3 flex-col gap-1 rounded-[3px] bg-text-primary px-1 pt-1 text-left text-[7px] font-semibold leading-none text-bg-window shadow-sm">
            {folder.labels[0]}
          </span>
        ) : null}
        {folder.labels[1].length > 0 ? (
          <span className="absolute left-[82px] top-[18px] flex h-[46px] w-[40px] rotate-2 flex-col gap-1 rounded-[3px] bg-text-primary px-1 pt-1 text-left text-[7px] font-semibold leading-none text-bg-window shadow-sm">
            {folder.labels[1]}
          </span>
        ) : null}
        {/* Translucent glass front with a soft, token-based gloss. */}
        <span
          className="absolute inset-x-[8px] bottom-[4px] h-[64px] rounded-[10px] border-t border-text-primary/25"
          style={{ backgroundImage: "var(--folder-front)" }}
        />
        <span className="pointer-events-none absolute inset-x-[16px] bottom-[46px] h-[10px] rounded-full bg-text-primary/15 blur-[2px]" />
        <span className="pointer-events-none absolute inset-x-[22px] bottom-[22px] h-[22px] rounded-full bg-text-primary/10 blur-md" />
      </span>
      <span className="flex flex-col gap-1">
        <span className="text-base font-semibold text-text-primary">{folder.name}</span>
        <span className="text-sm text-text-faint">{folder.meta}</span>
      </span>
    </button>
  );
}
