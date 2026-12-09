import { listen } from "@tauri-apps/api/event";
import type { Event } from "../generated/protocol";

/** Receives every event that the NEXUS core sends over `nexus://event`. */
export type NexusEventHandler = (event: Event) => void;

/**
 * Opens the core event channel and calls `handler` for every event.
 *
 * The desktop host forwards `Core::subscribe()` as the Tauri event `nexus://event`
 * (ARCHITECTURE.md 10). With `VITE_NEXUS_MOCK=1` the fixture transport provides a timed event
 * script instead, so Playwright can test live updates without a Tauri window.
 *
 * Returns a function that closes the subscription. Outside Tauri and outside the mock (for
 * example in a unit test without a host) it returns a no-op so callers do not need to special-case
 * the environment.
 */
export async function listenNexusEvents(handler: NexusEventHandler): Promise<() => void> {
  if (import.meta.env.VITE_NEXUS_MOCK === "1") {
    const { mockListenEvents } = await import("./nexus.mock");
    return mockListenEvents(handler);
  }

  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    return () => {};
  }

  return listen<Event>("nexus://event", (event) => handler(event.payload));
}