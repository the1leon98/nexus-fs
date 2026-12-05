import { describe, expect, it } from "vitest";
import type { FileEntry } from "../demo/demoData";
import {
  computeSelection,
  formatBytes,
  formatSelectionBytes,
  nextSortDirection,
  sortFiles,
  splitFileName,
} from "./fileList";

const alpha: FileEntry = {
  id: "a",
  name: "Alpha 10.pdf",
  kind: "pdf",
  icon: "pdf",
  modifiedIso: "2026-12-01T10:00:00",
  modifiedLabel: "1 Dec 2026",
  sizeBytes: 300,
  sizeLabel: "300 B",
  tags: [{ name: "Review", color: "yellow" }],
};

const beta: FileEntry = {
  id: "b",
  name: "Beta 2.docx",
  kind: "document",
  icon: "docx",
  modifiedIso: "2026-12-03T10:00:00",
  modifiedLabel: "3 Dec 2026",
  sizeBytes: 100,
  sizeLabel: "100 B",
  tags: [],
};

const gamma: FileEntry = {
  id: "c",
  name: "Gamma 1.jpg",
  kind: "image",
  icon: "jpg",
  modifiedIso: "2026-12-02T10:00:00",
  modifiedLabel: "2 Dec 2026",
  sizeBytes: 200,
  sizeLabel: "200 B",
  tags: [{ name: "Client", color: "blue" }],
};

const files = [alpha, beta, gamma];

describe("sortFiles", () => {
  it("sorts names with numeric awareness in both directions", () => {
    expect(sortFiles(files, "name", "asc").map((file) => file.id)).toEqual(["a", "b", "c"]);
    expect(sortFiles(files, "name", "desc").map((file) => file.id)).toEqual(["c", "b", "a"]);
  });

  it("sorts by modified timestamp, size and tag text", () => {
    expect(sortFiles(files, "modified", "asc").map((file) => file.id)).toEqual(["a", "c", "b"]);
    expect(sortFiles(files, "size", "desc").map((file) => file.id)).toEqual(["a", "c", "b"]);
    expect(sortFiles(files, "tags", "asc").map((file) => file.id)).toEqual(["b", "c", "a"]);
  });

  it("does not mutate the input array", () => {
    const copy = [...files];
    sortFiles(files, "size", "asc");
    expect(files).toEqual(copy);
  });
});

describe("nextSortDirection", () => {
  it("toggles the active column and picks a useful default for a new column", () => {
    expect(nextSortDirection("name", "asc", "name")).toBe("desc");
    expect(nextSortDirection("name", "desc", "name")).toBe("asc");
    expect(nextSortDirection("name", "asc", "modified")).toBe("desc");
    expect(nextSortDirection("modified", "desc", "name")).toBe("asc");
  });
});

describe("computeSelection", () => {
  it("replaces the selection for a plain click", () => {
    expect(computeSelection(files, ["a", "b"], "a", "c", "single")).toEqual(["c"]);
  });

  it("adds and removes ids for a toggle click", () => {
    expect(computeSelection(files, ["a"], "a", "b", "toggle")).toEqual(["a", "b"]);
    expect(computeSelection(files, ["a", "b"], "a", "b", "toggle")).toEqual(["a"]);
  });

  it("selects an inclusive range from the anchor, in both directions", () => {
    expect(computeSelection(files, ["a"], "a", "c", "range")).toEqual(["a", "b", "c"]);
    expect(computeSelection(files, ["c"], "c", "a", "range")).toEqual(["a", "b", "c"]);
  });

  it("falls back to the target when the anchor is missing", () => {
    expect(computeSelection(files, [], null, "b", "range")).toEqual(["b"]);
    expect(computeSelection(files, [], "missing", "b", "range")).toEqual(["b"]);
  });
});

describe("formatBytes", () => {
  it("uses compact binary units", () => {
    expect(formatBytes(640 * 1024)).toBe("640 KB");
    expect(formatBytes(2.4 * 1024 * 1024)).toBe("2.4 MB");
    expect(formatBytes(0)).toBe("0 KB");
  });
});

describe("formatSelectionBytes", () => {
  it("keeps one decimal for whole MB values like the design", () => {
    expect(formatSelectionBytes(3_171_942)).toBe("3.0 MB");
    expect(formatSelectionBytes(1_153_434)).toBe("1.1 MB");
    expect(formatSelectionBytes(640 * 1024)).toBe("640 KB");
  });
});

describe("splitFileName", () => {
  it("separates the extension and tolerates names without one", () => {
    expect(splitFileName("Brand Guidelines v4.docx")).toEqual({
      base: "Brand Guidelines v4",
      extension: ".docx",
    });
    expect(splitFileName("README")).toEqual({ base: "README", extension: "" });
    expect(splitFileName(".env")).toEqual({ base: ".env", extension: "" });
  });
});
