// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Event, StatusInfo } from "../generated/protocol";
import { useIndexStatus } from "./useIndexStatus";

const { nexusCall, listenNexusEvents, captured } = vi.hoisted(() => ({
  nexusCall: vi.fn(),
  listenNexusEvents: vi.fn(),
  captured: { handler: undefined as ((event: Event) => void) | undefined },
}));

vi.mock("../lib/nexus", () => ({ nexusCall }));
vi.mock("../lib/events", () => ({ listenNexusEvents }));

function status(scanning: boolean, files: number, lastFinishedAt?: number): StatusInfo {
  return {
    server_version: "0.1.0-test",
    protocol_version: "1.0",
    uptime_ms: 1000,
    roots_online: 1,
    roots_total: 1,
    index: {
      scanning,
      folders: 4,
      files,
      ...(lastFinishedAt === undefined ? {} : { last_finished_at: lastFinishedAt }),
    },
  };
}

describe("useIndexStatus", () => {
  beforeEach(() => {
    nexusCall.mockReset();
    listenNexusEvents.mockReset();
    captured.handler = undefined;
    listenNexusEvents.mockImplementation(
      async (handler: (event: Event) => void): Promise<() => void> => {
        captured.handler = handler;
        return () => {};
      },
    );
  });

  it("starts from system.status and follows index.progress events", async () => {
    nexusCall.mockResolvedValueOnce(status(true, 5));

    const { result } = renderHook(() => useIndexStatus());

    await waitFor(() => expect(result.current.scanning).toBe(true));
    expect(result.current.known).toBe(true);
    expect(result.current.files).toBe(5);

    nexusCall.mockResolvedValue(status(false, 7, 1_700_000_000_000));
    act(() => {
      captured.handler?.({
        event: "index.progress",
        root_id: "root-1",
        folders: 4,
        files: 7,
        done: true,
      });
    });
    expect(result.current.scanning).toBe(false);
    expect(result.current.files).toBe(7);
    expect(result.current.lastIndexedAt).not.toBeNull();
    await waitFor(() => expect(result.current.lastIndexedAt).toBe(1_700_000_000_000));

    act(() => {
      captured.handler?.({
        event: "index.progress",
        root_id: "root-1",
        folders: 4,
        files: 2,
        done: false,
      });
    });
    expect(result.current.scanning).toBe(true);
    expect(result.current.lastIndexedAt).toBeNull();
  });

  it("shows the end of the last successful run after a restart", async () => {
    nexusCall.mockResolvedValueOnce(status(false, 12, 1_699_000_000_000));

    const { result } = renderHook(() => useIndexStatus());

    await waitFor(() => expect(result.current.known).toBe(true));
    expect(result.current.scanning).toBe(false);
    expect(result.current.lastIndexedAt).toBe(1_699_000_000_000);
  });

  it("stays unknown when the core has no index status yet", async () => {
    nexusCall.mockResolvedValueOnce({
      server_version: "0.1.0-test",
      protocol_version: "1.0",
      uptime_ms: 1000,
      roots_online: 0,
      roots_total: 0,
      index: null,
    });

    const { result } = renderHook(() => useIndexStatus());

    await waitFor(() => expect(nexusCall).toHaveBeenCalled());
    expect(result.current.known).toBe(false);
    expect(result.current.scanning).toBe(false);
  });
});
