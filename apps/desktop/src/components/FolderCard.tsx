import type { CSSProperties, MouseEvent } from "react";
import type { FolderCardData } from "../demo/demoData";

interface FolderCardProps {
  readonly folder: FolderCardData;
  readonly onOpen?: (folder: FolderCardData) => void;
  readonly onContextMenu?: (folder: FolderCardData, event: MouseEvent<HTMLElement>) => void;
}

/**
 * Glass folder card (UI_SPEC.md 3.5).
 *
 * The graphic is pure CSS built from the `color.folder.*` tokens: a back sheet, two paper
 * sheets with type labels and a translucent glass front. No image is used.
 */
export function FolderCard({ folder, onOpen, onContextMenu }: FolderCardProps) {
  const variables = {
    "--folder-tab": `var(--nx-color-folder-${folder.color}-tab)`,
    "--folder-back": `var(--nx-color-folder-${folder.color}-back)`,
    "--folder-front": `var(--nx-color-folder-${folder.color}-front)`,
  } as CSSProperties;

  return (
    <button
      type="button"
      data-folder-color={folder.color}
      style={variables}
      onClick={() => onOpen?.(folder)}
      onDoubleClick={() => onOpen?.(folder)}
      onContextMenu={(event) => {
        if (onContextMenu) {
          event.preventDefault();
          onContextMenu(folder, event);
        }
      }}
      className="flex w-full flex-col items-center gap-3 rounded-xl border border-border-default bg-surface-card px-4 pb-4 pt-5 text-center hover:border-border-strong hover:bg-surface-hover"
    >
      <span aria-hidden="true" className="relative block h-[92px] w-[150px]">
        <span
          className="absolute left-[14px] top-[6px] h-[20px] w-[64px] rounded-t-md bg-[var(--folder-tab)]"
        />
        <span
          className="absolute inset-x-[12px] bottom-[4px] top-[18px] rounded-t-lg"
          style={{ backgroundImage: "var(--folder-back)" }}
        />
        {folder.labels[0].length > 0 ? (
          <span className="absolute left-[45px] top-[8px] flex h-[44px] w-[38px] flex-col gap-1 rounded-[3px] bg-text-primary px-1 pt-1 text-left text-[7px] font-semibold leading-none text-bg-window shadow-sm">
            {folder.labels[0]}
          </span>
        ) : null}
        {folder.labels[1].length > 0 ? (
          <span className="absolute left-[75px] top-[14px] flex h-[44px] w-[38px] flex-col gap-1 rounded-[3px] bg-text-primary px-1 pt-1 text-left text-[7px] font-semibold leading-none text-bg-window shadow-sm">
            {folder.labels[1]}
          </span>
        ) : null}
        <span
          className="absolute inset-x-[6px] bottom-0 h-[58px] rounded-lg border-t border-text-primary/20"
          style={{ backgroundImage: "var(--folder-front)" }}
        />
        <span className="absolute inset-x-[14px] bottom-[38px] h-[18px] rounded-full bg-text-primary/10 blur-md" />
      </span>
      <span className="flex flex-col gap-1">
        <span className="text-base font-semibold text-text-primary">{folder.name}</span>
        <span className="text-sm text-text-faint">{folder.meta}</span>
      </span>
    </button>
  );
}
