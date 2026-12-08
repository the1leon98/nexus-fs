// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntryDto, FilesListResult } from "../generated/protocol";
import { useFolder } from "./useFolder";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));

vi.mock("../lib/nexus", () => ({ nexusCall }));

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
  });

  it("loads the first page and appends the next cursor page", async () => {
    nexusCall
      .mockResolvedValueOnce(page(["a.txt", "b.txt"], "cursor-1"))
      .mockResolvedValueOnce(page(["c.txt"], null));

    const { result } = renderHook(() => useFolder("root-1", "Folder", "name", "asc"));

    await waitFor(() => expect(result.current.items).toHaveLength(2));
    expect(result.current.nextCursor).toBe("cursor-1");
    expect(result.current.loading).toBe(false);

    act(() => result.current.loadMore());

    await waitFor(() => expect(result.current.items).toHaveLength(3));
    expect(result.current.items.map((item) => item.name)).toEqual(["a.txt", "b.txt", "c.txt"]);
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

    await waitFor(() => expect(result.current.error).toBe("The storage area is offline."));
    expect(result.current.items).toEqual([]);
    expect(result.current.loading).toBe(false);
  });
});
