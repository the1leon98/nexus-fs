import { useCallback, useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { IconRail } from "./IconRail";
import { Sidebar } from "./Sidebar";
import { StatusBar } from "./StatusBar";
import { TitleBar } from "./TitleBar";
import { Toolbar } from "./Toolbar";
import { useRouteHistory, type RouteId } from "./routes";
import { getPreferenceStorage, readSidebarPreference, writeSidebarPreference } from "./sidebarState";
import { demoBreadcrumb } from "../demo/demoData";
import { ActivityPage } from "../pages/Activity";
import { AiWorkspacePage } from "../pages/AiWorkspace";
import { ExplorerPage } from "../pages/Explorer";
import { HomePage } from "../pages/Home";
import { SearchPage } from "../pages/Search";
import { SettingsPage } from "../pages/Settings";

/** Below this width the sidebar is hidden automatically (UI_SPEC.md 2). */
const SIDEBAR_MIN_WIDTH = 1040;
/** Below this width the details panel is hidden automatically (UI_SPEC.md 2). */
const DETAILS_MIN_WIDTH = 1200;

function useWindowWidth(): number {
  const [width, setWidth] = useState(() => window.innerWidth);

  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  return width;
}

function RouteContent({ route }: { route: RouteId }) {
  switch (route) {
    case "home":
      return <HomePage />;
    case "search":
      return <SearchPage />;
    case "ai":
      return <AiWorkspacePage />;
    case "activity":
      return <ActivityPage />;
    case "settings":
      return <SettingsPage />;
    case "explorer":
    default:
      return <ExplorerPage />;
  }
}

function DetailsPanel({ onClose }: { onClose: () => void }) {
  return (
    <aside
      aria-label="Details"
      className="flex w-details-panel flex-none flex-col border-l border-border-subtle bg-surface-panel px-[18px] py-4"
    >
      <div className="mb-3.5 flex items-center">
        <span className="flex-1 text-body font-semibold">Details</span>
        <button
          type="button"
          aria-label="Close details"
          title="Close details"
          onClick={onClose}
          className="flex h-[26px] w-[26px] items-center justify-center rounded-sm border-0 bg-transparent text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <X size={15} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>
      <div className="flex flex-1 items-center justify-center px-3 py-10 text-center text-base text-text-placeholder">
        Select a file to see its details.
      </div>
    </aside>
  );
}

/**
 * Application shell (UI_SPEC.md 2–3): title bar, icon rail, sidebar, toolbar, content area,
 * details panel and status bar. Routing and the shell state are local; pages render static
 * placeholders until the file engine arrives.
 */
export function AppShell() {
  const { route, navigate, back, forward, canGoBack, canGoForward } = useRouteHistory("explorer");
  const [sidebarOpen, setSidebarOpen] = useState(() =>
    readSidebarPreference(getPreferenceStorage()),
  );
  const [detailsOpen, setDetailsOpen] = useState(true);
  const width = useWindowWidth();
  const searchRef = useRef<HTMLInputElement>(null);

  const toggleSidebar = useCallback(() => {
    setSidebarOpen((open) => {
      const next = !open;
      writeSidebarPreference(getPreferenceStorage(), next);
      return next;
    });
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const ctrl = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();

      if (ctrl && !event.altKey && key === "k") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
        return;
      }
      if (ctrl && !event.altKey && key === "b") {
        event.preventDefault();
        toggleSidebar();
        return;
      }
      if (event.altKey && event.key === "ArrowLeft") {
        event.preventDefault();
        back();
        return;
      }
      if (event.altKey && event.key === "ArrowRight") {
        event.preventDefault();
        forward();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [back, forward, toggleSidebar]);

  const sidebarVisible = sidebarOpen && width >= SIDEBAR_MIN_WIDTH;
  const detailsVisible = detailsOpen && width >= DETAILS_MIN_WIDTH;

  return (
    <div className="flex h-full flex-col overflow-hidden bg-bg-window text-body text-text-primary">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <IconRail active={route} onNavigate={navigate} />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="flex min-h-0 flex-1">
            {sidebarVisible ? <Sidebar onOpenExplorer={() => navigate("explorer")} /> : null}
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
              <Toolbar
                sidebarOpen={sidebarOpen}
                onToggleSidebar={toggleSidebar}
                onBack={back}
                canGoBack={canGoBack}
                onForward={forward}
                canGoForward={canGoForward}
                breadcrumb={demoBreadcrumb}
                onBreadcrumb={() => navigate("explorer")}
                searchRef={searchRef}
                onSearchSubmit={() => navigate("search")}
                detailsOpen={detailsOpen}
                onToggleDetails={() => setDetailsOpen((open) => !open)}
              />
              <div className="flex min-h-0 flex-1">
                <main className="min-w-0 flex-1 overflow-auto">
                  <RouteContent route={route} />
                </main>
                {detailsVisible ? <DetailsPanel onClose={() => setDetailsOpen(false)} /> : null}
              </div>
            </div>
          </div>
          <StatusBar onShowActivity={() => navigate("activity")} />
        </div>
      </div>
    </div>
  );
}
