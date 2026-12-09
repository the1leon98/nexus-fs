// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  Event,
  FileEntryDto,
  FilesListResult,
} from "../generated/protocol";
import { useFolder } from "./useFolder";

const { nexusCall, eventHandlers } = vi.hoisted(() => ({
  nexusCall: vi.fn(),
  eventHandlers: [] as ((event: Event) => void)[],
}));

vi.mock("../lib/nexus", () => ({ nexusCall }));
vi.mock("../lib/events", () => ({
  listenNexusEvents: (handler: (event: Event) => void) => {
    eventHandlers.push(handler);
    return Promise.resolve(() => {
      eventHandlers.splice(eventHandlers.indexOf(handler), 1);
    });
  },
}));

function emit(event: Event): void {
  for (const handler of [...eventHandlers]) {
    handler(event);
  }
}

function entry(name: string): FileEntryDto {
  return {
    name,
    rel_path: name,
    kind: "file",
    size: 1,
    created_at: 1,
    modified_at: 1,
    hidden: false,
    read_only: false,
  };
}

function page(names: string[], next: string | null): FilesListResult {
  const items = names.map(entry);
  return {
    items,
    folders: 0,
    files: items.length,
    skipped: 0,
    next_cursor: next,
    index_fresh_at: null,
  };
}

describe("useFolder", () => {
  beforeEach(() => {
    nexusCall.mockReset();
    eventHandlers.length = 0;
  });

  it("loads the first page and appends the next cursor page", async () => {
    nexusCall
      .mockResolvedValueOnce(page(["a.txt", "b.txt"], "cursor-1"))
      .mockResolvedValueOnce(page(["c.txt"], null));

    const { result } = renderHook(() =>
      useFolder("root-1", "Folder", "name", "asc"),
    );

    await waitFor(() => expect(result.current.items).toHaveLength(2));
    expect(result.current.nextCursor).toBe("cursor-1");
    expect(result.current.loading).toBe(false);

    act(() => result.current.loadMore());

    await waitFor(() => expect(result.current.items).toHaveLength(3));
    expect(result.current.items.map((item) => item.name)).toEqual([
      "a.txt",
      "b.txt",
      "c.txt",
    ]);
    expect(result.current.nextCursor).toBeNull();
    expect(nexusCall).toHaveBeenCalledTimes(2);
    expect(nexusCall.mock.calls[1]?.[0]).toMatchObject({
      method: "files.list",
      params: { cursor: "cursor-1", rel_path: "Folder", root_id: "root-1" },
    });
  });

  it("starts empty and reports an error", async () => {
    nexusCall.mockRejectedValueOnce(new Error("The storage area is offline."));

    const { result } = renderHook(() => useFolder("root-1", "", "name", "asc"));

    await waitFor(() =>
      expect(result.current.error).toBe("The storage area is offline."),
    );
    expect(result.current.items).toEqual([]);
    expect(result.current.loading).toBe(false);
  });

  it("refreshes in place after index.changed and keeps the loaded entries while loading", async () => {
    let finish: (result: FilesListResult) => void = () => {};
    nexusCall
      .mockResolvedValueOnce(page(["a.txt", "b.txt"], "cursor-1"))
      .mockResolvedValueOnce(page(["c.txt"], null))
      .mockImplementationOnce(
        () =>
          new Promise<FilesListResult>((resolve) => {
            finish = resolve;
          }),
      );

    const { result } = renderHook(() =>
      useFolder("root-1", "Folder", "name", "asc"),
    );
    await waitFor(() => expect(result.current.items).toHaveLength(2));
    act(() => result.current.loadMore());
    await waitFor(() => expect(result.current.items).toHaveLength(3));
    await waitFor(() => expect(eventHandlers.length).toBeGreaterThan(0));

    act(() =>
      emit({
        event: "index.changed",
        root_id: "root-1",
        rel_path: "Folder",
      } as Event),
    );

    // While the refresh runs, the list stays as it was: no empty list, no loading state.
    expect(result.current.items).toHaveLength(3);
    expect(result.current.loading).toBe(false);
    expect(nexusCall.mock.calls[2]?.[0]).toMatchObject({
      method: "files.list",
      params: { rel_path: "Folder", root_id: "root-1" },
    });
    expect(nexusCall.mock.calls[2]?.[0].params.cursor).toBeUndefined();

    await act(async () => {
      finish(page(["a.txt", "b.txt", "c.txt", "new.txt"], null));
      await Promise.resolve();
    });
    await waitFor(() => expect(result.current.items).toHaveLength(4));
    expect(result.current.nextCursor).toBeNull();
  });

  it("ignores index.changed for other folders", async () => {
    nexusCall.mockResolvedValueOnce(page(["a.txt"], null));
    const { result } = renderHook(() =>
      useFolder("root-1", "Folder", "name", "asc"),
    );
    await waitFor(() => expect(result.current.items).toHaveLength(1));
    await waitFor(() => expect(eventHandlers.length).toBeGreaterThan(0));

    act(() =>
      emit({
        event: "index.changed",
        root_id: "root-1",
        rel_path: "Other",
      } as Event),
    );

    expect(nexusCall).toHaveBeenCalledTimes(1);
  });
});
