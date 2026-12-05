import { invoke } from "@tauri-apps/api/core";

/**
 * The only supported way for the frontend to reach the NEXUS core.
 *
 * The desktop host exposes one Tauri command, `nexus_call`, which accepts the JSON-RPC
 * envelope from API.md 2. This module wraps the envelope so components describe only the
 * method and its parameters.
 *
 * The request/response shapes are intentionally kept structural here. Typed protocol
 * modules are generated from `nexus-protocol` in S1-09 and will replace these temporary
 * helpers; no protocol type is duplicated by hand.
 */
export interface NexusRequest {
  /** Protocol method name, for example `system.status`. */
  method: string;
  /** Method parameters; defaults to an empty object. */
  params?: Record<string, unknown>;
}

/** A JSON-RPC error returned by the NEXUS core. */
export class NexusCallError extends Error {
  /** Stable NEXUS error code, for example `INVALID_ARGUMENT`. */
  readonly code: string;
  /** Whether the same request may succeed later. */
  readonly retryable: boolean;

  constructor(code: string, message: string, retryable = false) {
    super(message);
    this.name = "NexusCallError";
    this.code = code;
    this.retryable = retryable;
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
export async function nexusCall<T>(request: NexusRequest): Promise<T> {
  const id = nextRequestId;
  nextRequestId += 1;

  const response = await invoke<unknown>("nexus_call", {
    request: {
      jsonrpc: "2.0",
      id,
      method: request.method,
      params: request.params ?? {},
    },
  });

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
    throw new NexusCallError(code, message, data?.["retryable"] === true);
  }

  if (!("result" in response)) {
    throw new NexusCallError(
      "INTERNAL",
      "The desktop host returned neither a result nor an error.",
    );
  }

  return response["result"] as T;
}
