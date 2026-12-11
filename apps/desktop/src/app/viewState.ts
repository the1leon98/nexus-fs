/**
 * Persistence of the Explorer view (UI_SPEC.md 4.2: list or grid).
 *
 * The choice is global, not per folder. Every storage access is guarded so a webview that denies
 * `localStorage` keeps working with the in-memory state.
 */

import type { PreferenceStorage } from "./sidebarState";

/** Explorer views; kept in one place because the choice survives a restart. */
export type ExplorerView = "list" | "grid";

/** Key used in `localStorage`. */
export const VIEW_STORAGE_KEY = "nexus.explorer.view";

/** Reads the stored view; falls back to `fallback` when nothing valid is stored. */
export function readViewPreference(
  storage: PreferenceStorage | null,
  fallback: ExplorerView = "list",
): ExplorerView {
  if (storage === null) {
    return fallback;
  }
  try {
    const value = storage.getItem(VIEW_STORAGE_KEY);
    return value === "grid" || value === "list" ? value : fallback;
  } catch {
    return fallback;
  }
}

/** Stores the view; failures are ignored because the view is not critical. */
export function writeViewPreference(
  storage: PreferenceStorage | null,
  view: ExplorerView,
): void {
  if (storage === null) {
    return;
  }
  try {
    storage.setItem(VIEW_STORAGE_KEY, view);
  } catch {
    // Storage can be full or read-only; the in-memory state remains authoritative.
  }
}
