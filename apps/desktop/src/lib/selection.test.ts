import { describe, expect, it } from "vitest";
import { keepSelection, sameSelection } from "./selection";

describe("keepSelection", () => {
  it("keeps a selected file after it was renamed outside NEXUS", () => {
    const previous = [{ id: "a.txt", uid: "file-1" }];
    const current = [{ id: "renamed.txt", uid: "file-1" }];

    expect(keepSelection(previous, current, ["a.txt"])).toEqual(["renamed.txt"]);
  });

  it("keeps a path that still exists and remaps only the moved one", () => {
    const previous = [
      { id: "a.txt", uid: "file-1" },
      { id: "b.txt", uid: "file-2" },
    ];
    const current = [
      { id: "a.txt", uid: "file-1" },
      { id: "c.txt", uid: "file-2" },
    ];

    expect(keepSelection(previous, current, ["a.txt", "b.txt"])).toEqual([
      "a.txt",
      "c.txt",
    ]);
  });

  it("drops a selected file that really disappeared", () => {
    const previous = [{ id: "a.txt", uid: "file-1" }];
    const current = [{ id: "b.txt", uid: "file-2" }];

    expect(keepSelection(previous, current, ["a.txt"])).toEqual([]);
  });

  it("drops a file without a stable identity instead of guessing", () => {
    const previous = [{ id: "a.txt", uid: null }];
    const current = [{ id: "b.txt", uid: null }];

    expect(keepSelection(previous, current, ["a.txt"])).toEqual([]);
  });
});

describe("sameSelection", () => {
  it("compares order and content", () => {
    expect(sameSelection(["a", "b"], ["a", "b"])).toBe(true);
    expect(sameSelection(["a", "b"], ["b", "a"])).toBe(false);
    expect(sameSelection(["a"], ["a", "b"])).toBe(false);
  });
});
