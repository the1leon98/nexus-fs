import { useSyncExternalStore } from "react";

/** Message shown when the desktop host cannot reach `nexusd` (S6-03). */
export const SERVICE_UNREACHABLE_MESSAGE = "NEXUS service not reachable";

export interface ServiceConnectionState {
  readonly reachable: boolean;
  readonly protocolVersion: string | null;
  readonly error: string | null;
}

const INITIAL: ServiceConnectionState = {
  reachable: true,
  protocolVersion: null,
  error: null,
};

let state: ServiceConnectionState = INITIAL;
const listeners = new Set<() => void>();

function publish(next: ServiceConnectionState): void {
  if (
    next.reachable === state.reachable &&
    next.protocolVersion === state.protocolVersion &&
    next.error === state.error
  ) {
    return;
  }
  state = next;
  for (const listener of listeners) {
    listener();
  }
}

/** Records that a protocol call succeeded. */
export function reportServiceReachable(protocolVersion?: string): void {
  publish({
    reachable: true,
    protocolVersion: protocolVersion ?? state.protocolVersion,
    error: null,
  });
}

/** Records that the service answered `NEXUS service not reachable` or could not be contacted. */
export function reportServiceUnreachable(): void {
  publish({
    reachable: false,
    protocolVersion: null,
    error: SERVICE_UNREACHABLE_MESSAGE,
  });
}

/** Current connection state (exported for tests and non-React callers). */
export function getServiceConnection(): ServiceConnectionState {
  return state;
}

export function subscribeServiceConnection(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** React hook that follows the connection state to the NEXUS service. */
export function useServiceConnection(): ServiceConnectionState {
  return useSyncExternalStore(subscribeServiceConnection, getServiceConnection);
}
