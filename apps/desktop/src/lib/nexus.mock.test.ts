import { afterEach, describe, expect, it, vi } from "vitest";
import type { RpcRequest } from "../generated/protocol";
import { mockNexusCall } from "./nexus.mock";

const statusRequest: RpcRequest = {
  jsonrpc: "2.0",
  id: 1,
  method: "system.status",
  params: {},
};

interface MockResponse {
  readonly result?: { readonly protocol_version?: string; readonly server_version?: string };
  readonly error?: { readonly code?: number; readonly data?: { readonly nexus_code?: string } };
}

describe("mock transport", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.resetModules();
  });

  it("answers system.status from the fixture", async () => {
    const response = (await mockNexusCall(statusRequest)) as MockResponse;

    expect(response.result?.protocol_version).toBe("1.0");
    expect(response.result?.server_version).toBe("0.1.0-mock");
  });

  it("returns a JSON-RPC error for a method without a fixture", async () => {
    const unknownMethod = { ...statusRequest, method: "files.list" } as unknown as RpcRequest;
    const response = (await mockNexusCall(unknownMethod)) as MockResponse;

    expect(response.error?.code).toBe(-32601);
    expect(response.error?.data?.nexus_code).toBe("INVALID_ARGUMENT");
  });

  it("is off by default and switches on with VITE_NEXUS_MOCK=1", async () => {
    vi.resetModules();
    const disabled = await import("./nexus.mock");
    expect(disabled.isMockTransportEnabled).toBe(false);

    vi.stubEnv("VITE_NEXUS_MOCK", "1");
    vi.resetModules();
    const enabled = await import("./nexus.mock");
    expect(enabled.isMockTransportEnabled).toBe(true);
  });

  it("routes nexusCall through the mock when enabled", async () => {
    vi.stubEnv("VITE_NEXUS_MOCK", "1");
    vi.resetModules();

    const { nexusCall } = await import("./nexus");
    const result = await nexusCall({ method: "system.status", params: {} });

    expect(result.protocol_version).toBe("1.0");
  });
});
