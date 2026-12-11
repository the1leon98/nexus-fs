// @vitest-environment jsdom
import { renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const state = vi.hoisted(() => ({
  rootId: "root-1" as string | null,
  relPath: "",
  touchRecent: vi.fn(() => Promise.resolve()),
}));

vi.mock("./workspace", () => ({
  useWorkspace: () => ({
    currentRoot: state.rootId === null ? null : { root_id: state.rootId },
    relPath: state.relPath,
  }),
}));
vi.mock("./uiData", () => ({
  useUiData: () => ({ touchRecent: state.touchRecent }),
}));

import { useRecentTracking } from "./useRecentTracking";

describe("useRecentTracking", () => {
  beforeEach(() => {
    state.rootId = "root-1";
    state.relPath = "";
    state.touchRecent.mockClear();
  });

  it("records a folder opened anywhere in the app as recently opened", () => {
    const { rerender } = renderHook(() => useRecentTracking());
    expect(state.touchRecent).not.toHaveBeenCalled();

    state.relPath = "Logos";
    rerender();
    expect(state.touchRecent).toHaveBeenCalledTimes(1);
    expect(state.touchRecent).toHaveBeenCalledWith({
      root_id: "root-1",
      rel_path: "Logos",
    });

    state.relPath = "Logos\\Exports";
    rerender();
    expect(state.touchRecent).toHaveBeenLastCalledWith({
      root_id: "root-1",
      rel_path: "Logos\\Exports",
    });
  });

  it("records the same folder only once while it stays open", () => {
    state.relPath = "Logos";
    const { rerender } = renderHook(() => useRecentTracking());
    rerender();
    rerender();
    expect(state.touchRecent).toHaveBeenCalledTimes(1);
  });

  it("does not record the storage root itself or a missing root", () => {
    const { rerender } = renderHook(() => useRecentTracking());
    state.rootId = null;
    state.relPath = "Logos";
    rerender();
    expect(state.touchRecent).not.toHaveBeenCalled();
  });
});
