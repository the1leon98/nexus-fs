import type { ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * Own title bar (UI_SPEC.md 2, D-126).
 *
 * The bar is the drag region. Tauri's built-in drag handling maximizes the window on a double
 * click (`core:window:allow-internal-toggle-maximize`); the three window buttons call the Tauri
 * window API. Outside a Tauri host (for example in unit tests) those calls are ignored instead of
 * failing.
 */
function currentWindow(): ReturnType<typeof getCurrentWindow> | null {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

function WindowButton({
  label,
  onClick,
  danger = false,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick}
      className={`grid h-titlebar w-titlebar-button cursor-default place-items-center border-0 bg-transparent text-text-muted hover:text-text-primary ${
        danger ? "hover:bg-accent-close-hover hover:text-text-strong" : "hover:bg-surface-hover-strong"
      }`}
    >
      {children}
    </button>
  );
}

/** Window symbols drawn on a 12 px grid, so their lines are exactly one pixel wide. */
function WindowGlyph({ children }: { children: ReactNode }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      fill="none"
      stroke="currentColor"
      strokeWidth="1"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export function TitleBar() {
  return (
    <header
      data-tauri-drag-region
      className="flex h-titlebar flex-none select-none items-center border-b border-border-subtle bg-bg-chrome pl-4"
    >
      <div data-tauri-drag-region className="flex flex-1 items-center gap-2.5">
        <span
          aria-hidden="true"
          className="relative block h-[18px] w-[18px] rounded-xs border-[1.5px] border-text-primary"
        >
          <span className="absolute bottom-[3px] right-[3px] block h-[5px] w-[5px] rounded-2xs bg-accent-default shadow-accent-dot" />
        </span>
        <span className="text-md font-semibold tracking-[0.06em]">NEXUS FS</span>
      </div>
      <div className="flex h-full">
        <WindowButton label="Minimize" onClick={() => void currentWindow()?.minimize()}>
          <WindowGlyph>
            <path d="M1 6h10" />
          </WindowGlyph>
        </WindowButton>
        <WindowButton
          label="Maximize or restore"
          onClick={() => void currentWindow()?.toggleMaximize()}
        >
          <WindowGlyph>
            <rect x="1.5" y="1.5" width="9" height="9" rx="1.5" />
          </WindowGlyph>
        </WindowButton>
        <WindowButton label="Close" danger onClick={() => void currentWindow()?.close()}>
          <WindowGlyph>
            <path d="M1.5 1.5l9 9M10.5 1.5l-9 9" />
          </WindowGlyph>
        </WindowButton>
      </div>
    </header>
  );
}
