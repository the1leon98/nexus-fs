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
  readonly result?: {
    readonly protocol_version?: string;
    readonly server_version?: string;
    readonly roots?: readonly { readonly root_id: string }[];
    readonly items?: readonly { readonly name: string }[];
  };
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

  it("answers roots.list from the fixture", async () => {
    const response = (await mockNexusCall({
      jsonrpc: "2.0",
      id: 2,
      method: "roots.list",
      params: {},
    })) as MockResponse;

    expect(response.result?.roots?.map((root) => root.root_id)).toContain("root-demo-projects");
  });

  it("keeps an added root for later roots.list calls", async () => {
    const added = (await mockNexusCall({
      jsonrpc: "2.0",
      id: 3,
      method: "roots.add",
      params: { path: "C:\\NEXUS Demo\\New Storage" },
    })) as MockResponse & { result?: { root_id?: string; display_name?: string } };

    expect(added.result?.display_name).toBe("New Storage");

    const list = (await mockNexusCall({
      jsonrpc: "2.0",
      id: 4,
      method: "roots.list",
      params: {},
    })) as MockResponse;
    expect(list.result?.roots?.map((root) => root.root_id)).toContain(added.result?.root_id);
  });

  it("answers files.list from the fixture", async () => {
    const response = (await mockNexusCall({
      jsonrpc: "2.0",
      id: 5,
      method: "files.list",
      params: { root_id: "root-demo-projects", rel_path: "" },
    })) as MockResponse;

    expect(response.result?.items?.map((entry) => entry.name)).toContain("Brand Guidelines v4.docx");
  });

  it("returns a JSON-RPC error for a method without a fixture", async () => {
    const unknownMethod = { ...statusRequest, method: "files.remove" } as unknown as RpcRequest;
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
