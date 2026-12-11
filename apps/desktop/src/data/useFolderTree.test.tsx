// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntryDto, FilesListResult } from "../generated/protocol";
import { useFolderTree } from "./useFolderTree";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

function folder(name: string, relPath: string): FileEntryDto {
  return {
    name,
    rel_path: relPath,
    kind: "folder",
    size: null,
    created_at: 1,
    modified_at: 1,
    hidden: false,
    read_only: false,
  };
}

function listing(items: FileEntryDto[], folders: number, files: number): FilesListResult {
  return {
    items,
    folders,
    files,
    skipped: 0,
    next_cursor: null,
    index_fresh_at: null,
  };
}

describe("useFolderTree", () => {
  beforeEach(() => {
    nexusCall.mockReset();
    nexusCall.mockImplementation(
      (request: { params: { rel_path?: string; filter?: { kind?: string }; limit?: number } }) => {
        if (request.params.filter?.kind === "folder") {
          return Promise.resolve(
            request.params.rel_path === "Clients"
              ? listing([folder("Halden", "Clients\\Halden")], 1, 0)
              : listing([folder("Clients", "Clients"), folder("Archive", "Archive")], 2, 0),
          );
        }
        return Promise.resolve(
          listing(request.params.rel_path === "Clients" ? [] : [], 2, 3),
        );
      },
    );
  });

  it("loads the root folders and their counter pill", async () => {
    const { result } = renderHook(() => useFolderTree("root-1", "", 0));

    await waitFor(() => expect(result.current.childrenOf("")).toHaveLength(2));
    expect(result.current.childrenOf("")?.map((entry) => entry.name)).toEqual([
      "Clients",
      "Archive",
    ]);
    expect(result.current.countOf("")).toBe(5);
    expect(result.current.isExpanded("")).toBe(true);
    expect(result.current.loading).toBe(false);
  });

  it("loads a folder when it is expanded and expands the open path", async () => {
    const { result, rerender } = renderHook(
      ({ current }) => useFolderTree("root-1", current, 0),
      { initialProps: { current: "" } },
    );
    await waitFor(() => expect(result.current.childrenOf("")).toHaveLength(2));

    act(() => result.current.toggle("Clients"));
    await waitFor(() => expect(result.current.childrenOf("Clients")).toHaveLength(1));
    expect(result.current.isExpanded("Clients")).toBe(true);

    rerender({ current: "Clients\\Halden" });
    await waitFor(() => expect(result.current.isExpanded("Clients")).toBe(true));
  });

  it("starts a fresh tree for another storage area", async () => {
    const { result, rerender } = renderHook(
      ({ root }) => useFolderTree(root, "", 0),
      { initialProps: { root: "root-1" } },
    );
    await waitFor(() => expect(result.current.childrenOf("")).toHaveLength(2));

    rerender({ root: "root-2" });
    expect(result.current.childrenOf("")).toBeUndefined();
    await waitFor(() => expect(result.current.childrenOf("")).toHaveLength(2));
  });

  it("limits concurrent counter pills to eight calls", async () => {
    const many = Array.from({ length: 30 }, (_, index) =>
      folder(`Folder ${index}`, `Folder ${index}`),
    );
    let active = 0;
    let peak = 0;
    nexusCall.mockImplementation(
      (request: { params: { rel_path?: string; filter?: { kind?: string }; limit?: number } }) => {
        if (request.params.filter?.kind === "folder") {
          return Promise.resolve(
            request.params.rel_path === ""
              ? listing(many, many.length, 0)
              : listing([], 0, 0),
          );
        }
        active += 1;
        peak = Math.max(peak, active);
        return new Promise((resolve) => {
          setTimeout(() => {
            active -= 1;
            resolve(listing([], 0, 1));
          }, 5);
        });
      },
    );

    const { result } = renderHook(() => useFolderTree("root-1", "", 0));

    await waitFor(() => expect(result.current.childrenOf("")).toHaveLength(30));
    await waitFor(() => expect(result.current.countOf("Folder 29")).toBe(1));
    expect(peak).toBeGreaterThan(1);
    expect(peak).toBeLessThanOrEqual(8);
  });
});
