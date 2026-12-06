import type { RpcRequest } from "../generated/protocol";
import systemStatus from "../../e2e/fixtures/system-status.json";

/**
 * Fixture-backed stand-in for the Tauri command `nexus_call`.
 *
 * Playwright drives the real React app in a browser, where the Tauri command does not exist. When
 * the Vite dev server runs with `VITE_NEXUS_MOCK=1` (see `playwright.config.ts`), `nexus.ts` sends
 * its envelopes here instead. Every method answers from `e2e/fixtures/*.json`, so UI tests see the
 * same response shape the core produces.
 *
 * `nexus.ts` loads this module with a dynamic `import()` behind the build-time switch, so Rollup
 * drops the module and the fixtures from a production build (enforced by
 * `scripts/check-mock-bundle.mjs`).
 */
export const isMockTransportEnabled = import.meta.env.VITE_NEXUS_MOCK === "1";

/** Fixed responses, keyed by protocol method. Keep fixtures fake: no real paths or user data. */
const fixtures: Readonly<Record<string, unknown>> = {
  "system.status": systemStatus,
};

/**
 * Answers one JSON-RPC envelope from the fixtures.
 *
 * Methods without a fixture produce a JSON-RPC error so a forgotten fixture fails the test instead
 * of silently rendering an empty UI.
 */
export function mockNexusCall(envelope: RpcRequest): Promise<unknown> {
  const result = fixtures[envelope.method];
  if (result !== undefined) {
    return Promise.resolve({ jsonrpc: "2.0", id: envelope.id, result });
  }

  return Promise.resolve({
    jsonrpc: "2.0",
    id: envelope.id,
    error: {
      code: -32601,
      message: `No mock fixture for ${envelope.method}`,
      data: { nexus_code: "INVALID_ARGUMENT", retryable: false },
    },
  });
}
