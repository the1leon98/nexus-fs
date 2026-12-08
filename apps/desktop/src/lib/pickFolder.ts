import { invoke } from "@tauri-apps/api/core";

/**
 * Opens the native folder dialog through the desktop host (D-131).
 *
 * The dialog plugin stays in the Rust host; the frontend only receives the selected path and then
 * calls `roots.add` through `nexus_call`. Returns `null` when the dialog was cancelled.
 */
export async function pickFolder(): Promise<string | null> {
  if (import.meta.env.VITE_NEXUS_MOCK === "1") {
    const { MOCK_FOLDER_PATH } = await import("./nexus.mock");
    return MOCK_FOLDER_PATH;
  }
  return invoke<string | null>("pick_folder");
}
