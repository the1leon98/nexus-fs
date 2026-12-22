import { useCallback, useEffect, useRef, useState } from "react";
import { IconRail } from "./IconRail";
import { Sidebar } from "./Sidebar";
import { ServiceBanner } from "./ServiceBanner";
import { StatusBar } from "./StatusBar";
import { TitleBar } from "./TitleBar";
import { Toolbar } from "./Toolbar";
import { useRouteHistory, routes, type RouteId } from "./routes";
import {
  getPreferenceStorage,
  readSidebarPreference,
  writeSidebarPreference,
} from "./sidebarState";
import { useRecentTracking } from "./useRecentTracking";
import { WorkspaceProvider, useWorkspace } from "./workspace";
import { UiDataProvider } from "./uiData";
import { OperationsProvider } from "../data/useOperations";
import { ApprovalsProvider } from "../data/useApprovals";
import { readStartupError } from "../lib/startup";
import { nexusCall } from "../lib/nexus";
import {
  reportServiceReachable,
  reportServiceUnreachable,
  useServiceConnection,
} from "../lib/serviceConnection";
import type { SearchHit } from "../lib/search";
import { AddFoldersDialog } from "../components/AddFoldersDialog";
import { ActivityPage } from "../pages/Activity";
import { AiWorkspacePage } from "../pages/AiWorkspace";
import { ExplorerPage } from "../pages/Explorer";
import { HomePage } from "../pages/Home";
import { SearchPage, type SearchSeed } from "../pages/Search";
import { SettingsPage, type SettingsSection } from "../pages/Settings";
import { ProjectsPage } from "../pages/Projects";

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

interface StartupState {
  readonly checked: boolean;
  readonly error: string | null;
}

function useStartupError(): StartupState {
  const [state, setState] = useState<StartupState>({
    checked: false,
    error: null,
  });

  useEffect(() => {
    let active = true;
    void readStartupError().then((error) => {
      if (active) {
        setState({ checked: true, error });
      }
    });
    return () => {
      active = false;
    };
  }, []);

  return state;
}

function StartupError({ message }: { readonly message: string }) {
  return (
    <div
      role="alert"
      className="flex min-h-0 flex-1 items-center justify-center bg-bg-window px-6 text-text-primary"
    >
      <div className="w-full max-w-xl rounded-xl border border-border-default bg-surface-panel p-6">
        <h1 className="m-0 text-xl font-semibold">NEXUS FS could not start</h1>
        <p className="mb-0 mt-3 text-base text-text-secondary">{message}</p>
        <button
          type="button"
          onClick={() => window.location.reload()}
          className="mt-5 flex h-9 items-center justify-center rounded-lg border border-border-strong bg-surface-input px-4 text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
        >
          Try again
        </button>
      </div>
    </div>
  );
}

function RouteContent({
  route,
  detailsOpen,
  onCloseDetails,
  onOpenDetails,
  onOpenFolder,
  onOpenActivity,
  onOpenAi,
  onOpenSettings,
  settingsSection,
  searchSeed,
  onOpenSearchHit,
  projectId,
  onSelectProject,
}: {
  route: RouteId;
  detailsOpen: boolean;
  onCloseDetails: () => void;
  onOpenDetails: () => void;
  onOpenFolder: () => void;
  onOpenActivity: () => void;
  onOpenAi: () => void;
  onOpenSettings: (section: SettingsSection) => void;
  settingsSection: SettingsSection;
  searchSeed: SearchSeed;
  onOpenSearchHit: (hit: SearchHit) => void;
  projectId: string | null;
  onSelectProject: (projectId: string) => void;
}) {
  switch (route) {
    case "home":
      return <HomePage onOpenFolder={onOpenFolder} onOpenActivity={onOpenActivity} />;
    case "search":
      return <SearchPage seed={searchSeed} onOpenHit={onOpenSearchHit} />;
    case "ai":
      return <AiWorkspacePage onOpenSettings={onOpenSettings} />;
    case "activity":
      return <ActivityPage />;
    case "settings":
      return <SettingsPage initialSection={settingsSection} />;
    case "projects":
      return <ProjectsPage projectId={projectId} onSelect={onSelectProject} />;
    case "explorer":
    default:
      return (
        <ExplorerPage
          detailsOpen={detailsOpen}
          onCloseDetails={onCloseDetails}
          onOpenDetails={onOpenDetails}
          onOpenAi={onOpenAi}
          onManageAgents={() => onOpenSettings("agents")}
        />
      );
  }
}

function ShellLayout() {
  const { route, navigate, back, forward, canGoBack, canGoForward } =
    useRouteHistory("explorer");
  const workspace = useWorkspace();
  useRecentTracking();
  const [sidebarOpen, setSidebarOpen] = useState(() =>
    readSidebarPreference(getPreferenceStorage()),
  );
  const [detailsOpen, setDetailsOpen] = useState(true);
  const width = useWindowWidth();
  const searchRef = useRef<HTMLInputElement>(null);
  const [searchValue, setSearchValue] = useState("");
  const [searchSeed, setSearchSeed] = useState<SearchSeed>({
    query: "",
    tagIds: [],
    nonce: 0,
  });
  const [projectId, setProjectId] = useState<string | null>(null);
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("agents");
  const { reachable } = useServiceConnection();

  const openSettings = useCallback(
    (section: SettingsSection) => {
      setSettingsSection(section);
      navigate("settings");
    },
    [navigate],
  );

  const retryService = useCallback(() => {
    void nexusCall({ method: "system.status", params: {} })
      .then((result) => {
        reportServiceReachable(result.protocol_version);
      })
      .catch(() => {
        reportServiceUnreachable();
      });
  }, []);

  const openProject = useCallback(
    (id: string) => {
      setProjectId(id);
      navigate("projects");
    },
    [navigate],
  );

  const openSearch = useCallback(
    (query: string, tagIds: readonly string[] = [], tagLabel?: string) => {
      setSearchSeed((current) => ({
        query,
        tagIds,
        tagLabel,
        nonce: current.nonce + 1,
      }));
      navigate("search");
    },
    [navigate],
  );

  const openSearchHit = useCallback(
    (hit: SearchHit) => {
      if (hit.kind === "folder") {
        workspace.openFolder(hit.root_id, hit.rel_path);
      } else {
        workspace.revealFile(hit.root_id, hit.rel_path);
      }
      navigate("explorer");
    },
    [navigate, workspace],
  );

  const toggleSidebar = useCallback(() => {
    setSidebarOpen((open) => {
      const next = !open;
      writeSidebarPreference(getPreferenceStorage(), next);
      return next;
    });
  }, []);

  const folderBack = route === "explorer" && workspace.canGoBack;
  const folderForward = route === "explorer" && workspace.canGoForward;
  const pageLabel =
    route === "projects"
      ? "Projects"
      : (routes.find((entry) => entry.id === route)?.label ?? "Explorer");
  // The toolbar shows the page name outside the Explorer, like the reference screens (S4-06 review).
  const toolbarBreadcrumb =
    route === "explorer"
      ? workspace.breadcrumb
      : [{ label: pageLabel, current: true }];

  const goBack = useCallback(() => {
    if (folderBack) {
      workspace.goBack();
    } else {
      back();
    }
  }, [back, folderBack, workspace]);

  const goForward = useCallback(() => {
    if (folderForward) {
      workspace.goForward();
    } else {
      forward();
    }
  }, [folderForward, forward, workspace]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const ctrl = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();

      if (ctrl && !event.altKey && key === "k") {
        event.preventDefault();
        openSearch(searchValue);
        return;
      }
      if (ctrl && !event.altKey && key === "b") {
        event.preventDefault();
        toggleSidebar();
        return;
      }
      if (event.altKey && event.key === "ArrowLeft") {
        event.preventDefault();
        goBack();
        return;
      }
      if (event.altKey && event.key === "ArrowRight") {
        event.preventDefault();
        goForward();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [goBack, goForward, openSearch, searchValue, toggleSidebar]);

  const sidebarVisible = sidebarOpen && width >= SIDEBAR_MIN_WIDTH;
  const detailsVisible = detailsOpen && width >= DETAILS_MIN_WIDTH;

  return (
    <div className="flex h-full flex-col overflow-hidden bg-bg-window text-body text-text-primary">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <IconRail active={route} onNavigate={navigate} />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="flex min-h-0 flex-1">
            {sidebarVisible ? (
              <Sidebar
                onOpenExplorer={() => navigate("explorer")}
                onOpenTag={(tag) => openSearch("", [tag.tag_id], tag.name)}
                onOpenProject={openProject}
              />
            ) : null}
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
              <Toolbar
                sidebarOpen={sidebarOpen}
                onToggleSidebar={toggleSidebar}
                onBack={goBack}
                canGoBack={folderBack || canGoBack}
                onForward={goForward}
                canGoForward={folderForward || canGoForward}
                breadcrumb={toolbarBreadcrumb}
                onBreadcrumb={(index) => {
                  if (route === "explorer") {
                    workspace.openBreadcrumb(index);
                    navigate("explorer");
                  }
                }}
                searchRef={searchRef}
                searchValue={searchValue}
                onSearchValueChange={setSearchValue}
                onSearchSubmit={() => openSearch(searchValue)}
                detailsOpen={detailsOpen}
                onToggleDetails={() => setDetailsOpen((open) => !open)}
              />
              <div className="flex min-h-0 flex-1">
                <main className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
                  <RouteContent
                    route={route}
                    detailsOpen={detailsVisible}
                    onCloseDetails={() => setDetailsOpen(false)}
                    onOpenDetails={() => setDetailsOpen(true)}
                    onOpenFolder={() => navigate("explorer")}
                    onOpenActivity={() => navigate("activity")}
                    onOpenAi={() => navigate("ai")}
                    onOpenSettings={openSettings}
                    settingsSection={settingsSection}
                    searchSeed={searchSeed}
                    onOpenSearchHit={openSearchHit}
                    projectId={projectId}
                    onSelectProject={setProjectId}
                  />
                </main>
              </div>
              {workspace.addFoldersOpen ? (
                <AddFoldersDialog
                  roots={workspace.roots}
                  onAdd={workspace.addFolders}
                  onChooseFolder={() => {
                    workspace.setAddFoldersOpen(false);
                    void workspace.addRootFromDialog();
                  }}
                  onClose={() => workspace.setAddFoldersOpen(false)}
                />
              ) : null}
              {reachable ? null : <ServiceBanner onRetry={retryService} />}
              <StatusBar onOpenActivity={() => navigate("activity")} />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

/**
 * Application shell (UI_SPEC.md 2–3): title bar, icon rail, sidebar, toolbar, content area,
 * details panel and status bar. Storage and Explorer read real data through `nexus_call` (S2-08).
 */
export function AppShell() {
  const startup = useStartupError();

  if (!startup.checked) {
    return <div className="h-full bg-bg-window" />;
  }
  if (startup.error !== null) {
    return (
      <div className="flex h-full flex-col overflow-hidden bg-bg-window text-body text-text-primary">
        <TitleBar />
        <StartupError message={startup.error} />
      </div>
    );
  }

  return (
    <WorkspaceProvider>
      <UiDataProvider>
        <OperationsProvider>
          <ApprovalsProvider>
            <ShellLayout />
          </ApprovalsProvider>
        </OperationsProvider>
      </UiDataProvider>
    </WorkspaceProvider>
  );
}
