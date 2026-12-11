// @vitest-environment jsdom
import type { ReactNode } from "react";
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { UiDataProvider, useUiData } from "../app/uiData";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

const tag = { tag_id: "tag-1", name: "Client", color: null };

function wrapper({ children }: { readonly children: ReactNode }) {
  return <UiDataProvider>{children}</UiDataProvider>;
}

describe("useUiData", () => {
  beforeEach(() => {
    nexusCall.mockReset();
    nexusCall.mockImplementation((request: { method: string; params?: unknown }) => {
      switch (request.method) {
        case "ui.pins.list":
          return Promise.resolve({ pins: [] });
        case "ui.recent.list":
          return Promise.resolve({ entries: [] });
        case "tags.list":
          return Promise.resolve({ tags: [tag] });
        case "ui.appearance.set":
          return Promise.resolve({ color: "red" });
        case "tags.create":
          return Promise.resolve({ tag: { ...tag, tag_id: "tag-2", name: "Priority" } });
        default:
          return Promise.resolve({});
      }
    });
  });

  it("loads pins, recent entries and tags", async () => {
    const { result } = renderHook(() => useUiData(), { wrapper });

    await waitFor(() => expect(result.current.tags).toHaveLength(1));
    expect(result.current.tags[0]?.name).toBe("Client");
    expect(result.current.loading).toBe(false);
  });

  it("bumps the revision after a folder colour change and reloads listings", async () => {
    const { result } = renderHook(() => useUiData(), { wrapper });
    await waitFor(() => expect(result.current.tags).toHaveLength(1));

    await act(async () => {
      await result.current.setAppearance({ root_id: "root-1", rel_path: "Logos" }, "red");
    });

    expect(result.current.revision).toBe(1);
    expect(nexusCall).toHaveBeenCalledWith({
      method: "ui.appearance.set",
      params: { target: { root_id: "root-1", rel_path: "Logos" }, color: "red" },
    });
  });

  it("adds a created tag to the list", async () => {
    const { result } = renderHook(() => useUiData(), { wrapper });
    await waitFor(() => expect(result.current.tags).toHaveLength(1));

    await act(async () => {
      await result.current.createTag("Priority");
    });

    expect(result.current.tags.map((entry) => entry.name)).toEqual(["Client", "Priority"]);
  });
});
