import { invoke } from "@tauri-apps/api/core";
import type { RpcRequest, Request, Response } from "../generated/protocol";
import {
  SERVICE_UNREACHABLE_MESSAGE,
  reportServiceReachable,
  reportServiceUnreachable,
} from "./serviceConnection";

/**
 * The only supported way for the frontend to reach the NEXUS core.
 *
 * The desktop host exposes one Tauri command, `nexus_call`, which accepts the JSON-RPC
 * envelope from API.md 2. This module wraps the envelope so components describe only the
 * method and its parameters. With `VITE_NEXUS_MOCK=1` the envelope goes to the fixture
 * transport in `nexus.mock.ts` instead, which is how the Playwright UI tests run in a browser.
 *
 * The fixture transport is imported dynamically and only behind that build-time switch, so
 * Vite removes the module and its fixtures from the production bundle. `scripts/check-mock-bundle.mjs`
 * verifies that after every `npm run build`.
 *
 * All protocol types come from `src/generated/protocol.ts`, generated from the JSON schemas of
 * `nexus-protocol` (`npm run gen:types`). Never declare protocol types by hand here.
 */

/** The result payload of a generated response variant. */
type ResponseFor<M extends Request["method"]> = Extract<Response, { method: M }>["result"];

/** A JSON-RPC error returned by the NEXUS core. */
export class NexusCallError extends Error {
  /** Stable NEXUS error code, for example `INVALID_ARGUMENT`. */
  readonly code: string;
  /** Whether the same request may succeed later. */
  readonly retryable: boolean;
  /** Structured details from API.md 4, for example `details.reason` of `roots.add`. */
  readonly details?: Record<string, unknown>;

  constructor(
    code: string,
    message: string,
    retryable = false,
    details?: Record<string, unknown>,
  ) {
    super(message);
    this.name = "NexusCallError";
    this.code = code;
    this.retryable = retryable;
    this.details = details;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

let nextRequestId = 1;

/**
 * Sends one protocol request through the desktop host and returns the typed result.
 *
 * Throws {@link NexusCallError} when the core answers with a JSON-RPC error.
 */
export async function nexusCall<R extends Request>(
  request: R,
): Promise<ResponseFor<R["method"]>> {
  const id = nextRequestId;
  nextRequestId += 1;

  const envelope: RpcRequest = {
    jsonrpc: "2.0",
    id,
    ...request,
  };

  let response: unknown;
  if (import.meta.env.VITE_NEXUS_MOCK === "1") {
    const { mockNexusCall } = await import("./nexus.mock");
    response = await mockNexusCall(envelope);
  } else {
    response = await invoke<unknown>("nexus_call", { request: envelope });
  }

  if (!isRecord(response)) {
    throw new NexusCallError("INTERNAL", "The desktop host returned a malformed response.");
  }

  const error = response["error"];
  if (isRecord(error)) {
    const data = isRecord(error["data"]) ? error["data"] : undefined;
    const code = typeof data?.["nexus_code"] === "string" ? data["nexus_code"] : "INTERNAL";
    const message =
      typeof error["message"] === "string"
        ? error["message"]
        : "The NEXUS core rejected the request.";
    const details = isRecord(data?.["details"]) ? data["details"] : undefined;
    if (message === SERVICE_UNREACHABLE_MESSAGE) {
      reportServiceUnreachable();
    }
    throw new NexusCallError(code, message, data?.["retryable"] === true, details);
  }

  if (!("result" in response)) {
    throw new NexusCallError(
      "INTERNAL",
      "The desktop host returned neither a result nor an error.",
    );
  }

  reportServiceReachable();
  return response["result"] as ResponseFor<R["method"]>;
}
