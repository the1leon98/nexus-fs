import { showHidden } from "../lib/visibleText";
import type { CSSProperties, MouseEvent } from "react";
import type { FolderCardData } from "../demo/demoData";

interface FolderCardProps {
  readonly folder: FolderCardData;
  /** Whether the card is part of the current selection (needed for Ctrl+C, S6-00). */
  readonly selected?: boolean;
  /** Home shows the same graphic 1.25 times larger. */
  readonly size?: "default" | "large";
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
 * sheets with type labels and a frosted glass front that blurs them. No image is used. All
 * measures come from the approved design.
 *
 * A card behaves like a window in Explorer: one click selects it, a double click opens it. Text is
 * not selectable and the second click of a double click does not start a text selection, so
 * double-clicking a card never marks the page (S6-00).
 */
export function FolderCard({
  folder,
  selected = false,
  size = "default",
  onSelect,
  onOpen,
  onContextMenu,
}: FolderCardProps) {
  const variables = {
    "--folder-tab": `var(--nx-color-folder-${folder.color}-tab)`,
    "--folder-back": `var(--nx-color-folder-${folder.color}-back)`,
    "--folder-front": `var(--nx-color-folder-${folder.color}-front)`,
  } as CSSProperties;
  const large = size === "large";
  const hasPaper = folder.labels.some((label) => label.length > 0);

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
      className={`relative flex w-full select-none flex-col items-center rounded-xl border text-center ${
        large ? "gap-4 px-4 pb-[18px] pt-6" : "gap-3 px-3 pb-3.5 pt-[18px]"
      } ${
        selected
          ? "border-border-selected bg-surface-menu-hover"
          : "border-border-default bg-surface-card hover:bg-surface-menu-hover"
      }`}
    >
      {selected ? (
        <span
          aria-hidden="true"
          className="absolute -left-px top-1/2 -mt-3 h-6 w-[3px] rounded-r-2xs bg-accent-default shadow-accent-bar"
        />
      ) : null}
      <span
        aria-hidden="true"
        className={`flex items-center justify-center ${large ? "h-[100px] w-[130px]" : "h-20 w-[104px]"}`}
      >
        <span className={`relative block h-20 w-[104px] flex-none ${large ? "scale-125" : ""}`}>
          {/* Back sheet: tab and body in the folder colour. */}
          <span className="absolute left-2 top-1 h-4 w-[38px] rounded-tl-sm rounded-tr-lg bg-[var(--folder-tab)]" />
          <span
            className="absolute inset-x-2 top-2.5 h-[58px] rounded-lg"
            style={{ backgroundImage: "var(--folder-back)" }}
          />
          {/* Two paper sheets with the folder's most common file types; an empty folder has none. */}
          {hasPaper ? (
            <>
              <span
                className="absolute left-[18px] top-0.5 h-11 w-11 -rotate-[5deg] rounded-xs shadow-folder-paper"
                style={{ backgroundImage: "var(--nx-color-folder-paper-front)" }}
              >
                <span className="absolute left-1 top-[3px] text-[7px] font-bold leading-none text-text-subtle">
                  {folder.labels[0]}
                </span>
              </span>
              <span
                className="absolute left-10 top-3 h-10 w-11 rotate-[5deg] rounded-xs shadow-folder-paper"
                style={{ backgroundImage: "var(--nx-color-folder-paper-back)" }}
              >
                <span className="absolute right-[5px] top-[5px] text-[8px] font-bold leading-none text-text-subtle">
                  {folder.labels[1]}
                </span>
              </span>
            </>
          ) : null}
          {/* Frosted glass front. */}
          <span
            className="absolute inset-x-0 bottom-0 h-[52px] rounded-xl border border-border-glass shadow-folder-glass backdrop-blur-[9px]"
            style={{ backgroundImage: "var(--folder-front)" }}
          />
        </span>
      </span>
      <span className={`flex w-full min-w-0 flex-col ${large ? "gap-1" : "gap-[3px]"}`}>
        <span
          className={`truncate text-text-primary ${large ? "text-lg font-semibold" : "text-body font-medium"}`}
        >
          {showHidden(folder.name)}
        </span>
        <span className={`text-text-faint ${large ? "text-md" : "text-sm"}`}>{folder.meta}</span>
      </span>
    </button>
  );
}
