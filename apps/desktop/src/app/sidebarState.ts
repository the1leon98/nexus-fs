/**
 * Persistence of the sidebar visibility (UI_SPEC.md 3.2: the state survives a restart).
 *
 * Browsers and embedded webviews can deny access to `localStorage` (for example in private
 * windows). Every access is guarded so the shell keeps working with the in-memory state.
 */

/** Key used in `localStorage`. */
export const SIDEBAR_STORAGE_KEY = "nexus.sidebar.open";

/** Minimal storage surface so tests can pass a plain object. */
export type PreferenceStorage = Pick<Storage, "getItem" | "setItem">;

/** Returns `localStorage`, or `null` when the environment denies access. */
export function getPreferenceStorage(): PreferenceStorage | null {
  try {
    const storage = window.localStorage;
    const probe = "__nexus_probe__";
    storage.setItem(probe, "1");
    storage.removeItem(probe);
    return storage;
  } catch {
    return null;
  }
}

/** Reads the stored sidebar state; falls back to `fallback` when nothing valid is stored. */
export function readSidebarPreference(
  storage: PreferenceStorage | null,
  fallback = true,
): boolean {
  if (storage === null) {
    return fallback;
  }
  try {
    const value = storage.getItem(SIDEBAR_STORAGE_KEY);
    if (value === "true") {
      return true;
    }
    if (value === "false") {
      return false;
    }
    return fallback;
  } catch {
    return fallback;
  }
}

/** Stores the sidebar state; failures are ignored because the state is not critical. */
export function writeSidebarPreference(storage: PreferenceStorage | null, open: boolean): void {
  if (storage === null) {
    return;
  }
  try {
    storage.setItem(SIDEBAR_STORAGE_KEY, open ? "true" : "false");
  } catch {
    // Storage can be full or read-only; the in-memory state remains authoritative.
  }
}
