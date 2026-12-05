import type { ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";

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
          <span className="absolute bottom-[3px] right-[3px] block h-[5px] w-[5px] rounded-2xs bg-accent-default shadow-[0_0_6px_var(--nx-color-accent-glow)]" />
        </span>
        <span className="text-md font-semibold tracking-[0.06em]">NEXUS FS</span>
      </div>
      <div className="flex h-full">
        <WindowButton label="Minimize" onClick={() => void currentWindow()?.minimize()}>
          <Minus size={12} strokeWidth={1} aria-hidden="true" />
        </WindowButton>
        <WindowButton
          label="Maximize or restore"
          onClick={() => void currentWindow()?.toggleMaximize()}
        >
          <Square size={12} strokeWidth={1} aria-hidden="true" />
        </WindowButton>
        <WindowButton label="Close" danger onClick={() => void currentWindow()?.close()}>
          <X size={12} strokeWidth={1} aria-hidden="true" />
        </WindowButton>
      </div>
    </header>
  );
}
