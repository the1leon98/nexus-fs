// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { OperationSummaryDto } from "../generated/protocol";
import { OperationsProvider, useOperations } from "./useOperations";

const mocks = vi.hoisted(() => ({
  nexusCall: vi.fn(),
  handler: { current: null as ((event: unknown) => void) | null },
}));

vi.mock("../lib/nexus", () => ({ nexusCall: mocks.nexusCall }));
vi.mock("../lib/events", () => ({
  listenNexusEvents: vi.fn(async (handler: (event: unknown) => void) => {
    mocks.handler.current = handler;
    return () => {
      mocks.handler.current = null;
    };
  }),
}));

function operation(overrides: Partial<OperationSummaryDto> = {}): OperationSummaryDto {
  return {
    op_id: "op-1",
    kind: "rename",
    status: "succeeded",
    summary: "Rename a.txt to b.txt",
    principal: "user:desktop",
    root_id: "root-1",
    created_at: 1,
    started_at: 1,
    finished_at: 2,
    error_code: null,
    undo_of: null,
    undone_by: null,
    ...overrides,
  };
}

function wrapper({ children }: { readonly children: ReactNode }) {
  return <OperationsProvider>{children}</OperationsProvider>;
}

describe("useOperations", () => {
  beforeEach(() => {
    mocks.nexusCall.mockReset();
    mocks.handler.current = null;
  });

  it("loads the history but keeps operations of another session out of Ctrl+Z", async () => {
    mocks.nexusCall.mockImplementation((request: { method: string }) =>
      request.method === "ops.history"
        ? Promise.resolve({ operations: [operation()], next_cursor: null })
        : Promise.reject(new Error("unexpected")),
    );

    const { result } = renderHook(() => useOperations(), { wrapper });
    await waitFor(() => expect(result.current.history).toHaveLength(1));
    expect(result.current.history[0]?.op_id).toBe("op-1");
    // Nothing was performed in this window, so Ctrl+Z has nothing to undo.
    expect(result.current.lastSessionOperation).toBeNull();
  });

  it("records an operation of this window and forgets it after an undo", async () => {
    mocks.nexusCall.mockImplementation((request: { method: string }) => {
      if (request.method === "ops.history") {
        return Promise.resolve({ operations: [], next_cursor: null });
      }
      if (request.method === "ops.get") {
        return Promise.resolve({ operation: { ...operation(), items: [] } });
      }
      if (request.method === "ops.undo") {
        return Promise.resolve({
          op_id: "op-undo",
          status: "succeeded",
          summary: "Undo Rename a.txt to b.txt",
          items: [],
        });
      }
      return Promise.reject(new Error("unexpected"));
    });

    const { result } = renderHook(() => useOperations(), { wrapper });
    await waitFor(() => expect(result.current.loading).toBe(false));

    await act(async () => {
      await result.current.record("op-1");
    });
    expect(result.current.lastSessionOperation?.op_id).toBe("op-1");
    expect(result.current.revision).toBeGreaterThan(0);

    await act(async () => {
      await result.current.undo("op-1");
    });
    expect(mocks.nexusCall).toHaveBeenCalledWith({
      method: "ops.undo",
      params: { op_id: "op-1" },
    });
    expect(result.current.lastSessionOperation).toBeNull();
  });

  it("reloads the history shortly after an index change", async () => {
    let calls = 0;
    mocks.nexusCall.mockImplementation((request: { method: string }) => {
      if (request.method !== "ops.history") {
        return Promise.reject(new Error("unexpected"));
      }
      calls += 1;
      return Promise.resolve({
        operations:
          calls === 1 ? [operation()] : [operation({ op_id: "op-2" }), operation()],
        next_cursor: null,
      });
    });

    const { result } = renderHook(() => useOperations(), { wrapper });
    await waitFor(() => expect(result.current.history).toHaveLength(1));

    await act(async () => {
      mocks.handler.current?.({
        event: "index.changed",
        root_id: "root-1",
        rel_path: "",
      });
    });
    await waitFor(() => expect(result.current.history).toHaveLength(2), {
      timeout: 2000,
    });
    expect(result.current.history[0]?.op_id).toBe("op-2");
  });
});
