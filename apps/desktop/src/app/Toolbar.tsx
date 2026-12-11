import type { RefObject } from "react";
import { ChevronLeft, ChevronRight, PanelLeft, PanelRight, Search } from "lucide-react";
import type { BreadcrumbItem } from "../demo/demoData";

interface ToolbarProps {
  readonly sidebarOpen: boolean;
  readonly onToggleSidebar: () => void;
  readonly onBack: () => void;
  readonly canGoBack: boolean;
  readonly onForward: () => void;
  readonly canGoForward: boolean;
  readonly breadcrumb: readonly BreadcrumbItem[];
  readonly onBreadcrumb: (index: number) => void;
  readonly searchRef: RefObject<HTMLInputElement | null>;
  readonly searchValue: string;
  readonly onSearchValueChange: (value: string) => void;
  readonly onSearchSubmit: () => void;
  readonly detailsOpen: boolean;
  readonly onToggleDetails: () => void;
}

const iconButton =
  "flex h-[30px] w-[30px] flex-none items-center justify-center rounded-md border-0 bg-transparent text-text-subtle hover:bg-surface-hover-strong hover:text-text-primary";

/**
 * Toolbar with sidebar toggle, route history, breadcrumb, search field and details toggle
 * (UI_SPEC.md 3.3).
 */
export function Toolbar({
  sidebarOpen,
  onToggleSidebar,
  onBack,
  canGoBack,
  onForward,
  canGoForward,
  breadcrumb,
  onBreadcrumb,
  searchRef,
  searchValue,
  onSearchValueChange,
  onSearchSubmit,
  detailsOpen,
  onToggleDetails,
}: ToolbarProps) {
  return (
    <div className="flex h-13 flex-none items-center gap-1.5 border-b border-border-subtle bg-bg-window px-3.5">
      <button
        type="button"
        title="Toggle sidebar (Ctrl B)"
        aria-label="Toggle sidebar"
        aria-pressed={sidebarOpen}
        onClick={onToggleSidebar}
        className={iconButton}
      >
        <PanelLeft size={17} strokeWidth={1.75} aria-hidden="true" />
      </button>

      <span aria-hidden="true" className="mx-1 h-[18px] w-px bg-border-strong" />

      <button
        type="button"
        title="Back (Alt+Left)"
        aria-label="Back"
        onClick={onBack}
        disabled={!canGoBack}
        className={`${iconButton} disabled:cursor-default disabled:text-text-faint disabled:opacity-50 disabled:hover:bg-transparent`}
      >
        <ChevronLeft size={17} strokeWidth={1.75} aria-hidden="true" />
      </button>
      <button
        type="button"
        title="Forward (Alt+Right)"
        aria-label="Forward"
        onClick={onForward}
        disabled={!canGoForward}
        className={`${iconButton} disabled:cursor-default disabled:text-text-faint disabled:opacity-50 disabled:hover:bg-transparent`}
      >
        <ChevronRight size={17} strokeWidth={1.75} aria-hidden="true" />
      </button>

      <nav aria-label="Breadcrumb" className="ml-1.5 flex min-w-0 flex-1 items-center gap-1">
        {breadcrumb.map((item, index) => (
          <span key={`${item.label}-${index}`} className="flex min-w-0 items-center gap-1">
            {index > 0 ? (
              <ChevronRight
                size={14}
                strokeWidth={2}
                aria-hidden="true"
                className="flex-none text-text-placeholder"
              />
            ) : null}
            <button
              type="button"
              onClick={() => onBreadcrumb(index)}
              aria-current={item.current ? "page" : undefined}
              className={`max-w-48 truncate rounded-xs px-1.5 py-1 hover:bg-surface-menu-hover ${
                item.current
                  ? "font-medium text-text-strong"
                  : "text-text-tertiary hover:text-text-primary"
              }`}
            >
              {item.label}
            </button>
          </span>
        ))}
      </nav>

      <div className="flex h-[34px] w-64 flex-none items-center gap-2 rounded-lg border border-border-strong bg-surface-input pl-3 pr-1.5 text-text-placeholder focus-within:border-focus-ring lg:w-[300px]">
        <Search size={15} strokeWidth={1.75} aria-hidden="true" className="flex-none" />
        <input
          ref={searchRef}
          type="search"
          aria-label="Search files and content"
          placeholder="Search files and content…"
          value={searchValue}
          onChange={(event) => onSearchValueChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              onSearchSubmit();
            }
          }}
          className="min-w-0 flex-1 border-0 bg-transparent p-0 text-md text-text-primary outline-none placeholder:text-text-placeholder"
        />
        <span aria-hidden="true" className="flex flex-none gap-[3px]">
          <kbd className="flex h-5 items-center rounded-xs border border-border-strong bg-surface-hover-strong px-1.5 text-xs leading-5 text-text-muted">
            Ctrl
          </kbd>
          <kbd className="flex h-5 items-center rounded-xs border border-border-strong bg-surface-hover-strong px-1.5 text-xs leading-5 text-text-muted">
            K
          </kbd>
        </span>
      </div>

      <button
        type="button"
        title="Details panel"
        aria-label="Details panel"
        aria-pressed={detailsOpen}
        onClick={onToggleDetails}
        className={`${iconButton} ml-1 ${detailsOpen ? "bg-surface-hover-strong text-text-secondary" : ""}`}
      >
        <PanelRight size={17} strokeWidth={1.75} aria-hidden="true" />
      </button>
    </div>
  );
}
