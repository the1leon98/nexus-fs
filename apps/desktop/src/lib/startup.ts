import { invoke } from "@tauri-apps/api/core";

/**
 * Reads why the desktop host could not start the core.
 *
 * The host keeps running so the message can be shown even in a release build (S2-08); a host
 * without the command (older build) or the browser mock reports "no error".
 */
export async function readStartupError(): Promise<string | null> {
  if (import.meta.env.VITE_NEXUS_MOCK === "1") {
    return null;
  }
  try {
    return await invoke<string | null>("startup_error");
  } catch {
    return null;
  }
}
