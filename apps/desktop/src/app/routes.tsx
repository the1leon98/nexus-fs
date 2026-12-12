import { useCallback, useState } from "react";

/** The six top-level areas of the application. */
export type RouteId = "home" | "explorer" | "search" | "ai" | "activity" | "settings" | "projects";

export interface RouteDefinition {
  readonly id: RouteId;
  readonly label: string;
}

/** All areas in navigation order. Settings is rendered separately at the bottom of the rail. */
export const routes: readonly RouteDefinition[] = [
  { id: "home", label: "Home" },
  { id: "explorer", label: "Explorer" },
  { id: "search", label: "Search" },
  { id: "ai", label: "AI Workspace" },
  { id: "activity", label: "Activity" },
  { id: "settings", label: "Settings" },
];

export interface RouteHistory {
  readonly route: RouteId;
  readonly navigate: (id: RouteId) => void;
  readonly back: () => void;
  readonly forward: () => void;
  readonly canGoBack: boolean;
  readonly canGoForward: boolean;
}

interface HistoryState {
  readonly entries: readonly RouteId[];
  readonly index: number;
}

/**
 * Small in-memory navigation history for the shell (UI_SPEC.md 3.3).
 *
 * Navigating from an earlier entry drops the forward entries, like a browser. The history is not
 * persisted; it belongs to the current window session.
 */
export function useRouteHistory(initial: RouteId = "explorer"): RouteHistory {
  const [state, setState] = useState<HistoryState>({ entries: [initial], index: 0 });

  const navigate = useCallback((id: RouteId) => {
    setState((current) => {
      if (current.entries[current.index] === id) {
        return current;
      }
      const entries = [...current.entries.slice(0, current.index + 1), id];
      return { entries, index: entries.length - 1 };
    });
  }, []);

  const back = useCallback(() => {
    setState((current) => (current.index === 0 ? current : { ...current, index: current.index - 1 }));
  }, []);

  const forward = useCallback(() => {
    setState((current) =>
      current.index >= current.entries.length - 1 ? current : { ...current, index: current.index + 1 },
    );
  }, []);

  return {
    route: state.entries[state.index] ?? initial,
    navigate,
    back,
    forward,
    canGoBack: state.index > 0,
    canGoForward: state.index < state.entries.length - 1,
  };
}
