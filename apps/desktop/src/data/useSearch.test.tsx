// @vitest-environment jsdom
import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchResult } from "../generated/protocol";
import { useSearch, type SearchQuery } from "./useSearch";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

function hit(name: string, match: "name" | "content") {
  return {
    root_id: "root-1",
    rel_path: name,
    name,
    kind: "file" as const,
    size: 10,
    modified_at: 1,
    match,
  };
}

function result(names: string[], match: "name" | "content", tookMs = 40): SearchResult {
  return {
    items: names.map((name) => hit(name, match)),
    next_cursor: null,
    type_counts: { txt: names.length },
    type_counts_capped: false,
    total: names.length,
    total_capped: false,
    took_ms: tookMs,
    index_fresh_at: 1,
  };
}

const base: SearchQuery = {
  text: "alpha",
  mode: "both",
  tagIds: [],
  ext: [],
  modified: "any",
  size: "any",
  rootIds: null,
};

describe("useSearch", () => {
  beforeEach(() => {
    nexusCall.mockReset();
  });

  it("merges name and content hits and keeps both match badges", async () => {
    nexusCall.mockImplementation((request: { method: string }) =>
      Promise.resolve(
        request.method === "search.files"
          ? result(["alpha.txt", "shared.txt"], "name")
          : result(["shared.txt", "content.txt"], "content"),
      ),
    );

    const { result: state } = renderHook(() => useSearch(base));

    await waitFor(() => expect(state.current.items).toHaveLength(3));
    expect(state.current.items.map((item) => item.name)).toEqual([
      "alpha.txt",
      "shared.txt",
      "content.txt",
    ]);
    expect(state.current.items[1]).toMatchObject({ nameMatch: true, contentMatch: true });
    expect(state.current.tookMs).toBe(40);
    expect(state.current.typeCounts).toEqual({ txt: 2 });
  });

  it("discards an answer that belongs to an older query", async () => {
    let resolveAlpha: (value: SearchResult) => void = () => {};
    const alpha = new Promise<SearchResult>((resolve) => {
      resolveAlpha = resolve;
    });
    nexusCall.mockImplementation((request: { params: { query?: string } }) => {
      if (request.params.query === "alpha") {
        return alpha;
      }
      return Promise.resolve(result(["beta.txt"], "name"));
    });

    let query = base.text;
    const { result: state, rerender } = renderHook(() => useSearch({ ...base, text: query }));

    await new Promise((resolve) => setTimeout(resolve, 220));
    query = "beta";
    rerender();

    await waitFor(() => expect(state.current.items.map((item) => item.name)).toEqual(["beta.txt"]));

    resolveAlpha(result(["old-alpha.txt"], "name"));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(state.current.items.map((item) => item.name)).toEqual(["beta.txt"]);
  });

  it("asks only search.content in content mode", async () => {
    nexusCall.mockResolvedValue(result(["content.txt"], "content"));

    const { result: state } = renderHook(() => useSearch({ ...base, mode: "content" }));

    await waitFor(() => expect(state.current.items).toHaveLength(1));
    expect(nexusCall).toHaveBeenCalledTimes(1);
    expect(nexusCall.mock.calls[0]?.[0]).toMatchObject({
      method: "search.content",
      params: { query: "alpha" },
    });
  });

  it("stays idle without a query and without a tag filter", async () => {
    const { result: state } = renderHook(() => useSearch({ ...base, text: "   " }));

    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(nexusCall).not.toHaveBeenCalled();
    expect(state.current.searched).toBe(false);
    expect(state.current.items).toEqual([]);
  });
});
