import { describe, expect, it } from "vitest";
import type { SearchHitDto } from "../generated/protocol";
import {
  highlightParts,
  mergeSearchHits,
  resultSummary,
  snippetFor,
  typeGroupCounts,
} from "./search";

function hit(name: string, match: "name" | "content"): SearchHitDto {
  return {
    root_id: "root-1",
    rel_path: name,
    name,
    kind: "file",
    size: 10,
    modified_at: 1,
    match,
  };
}

describe("mergeSearchHits", () => {
  it("keeps name hits first and merges an entry that matched both", () => {
    const merged = mergeSearchHits(
      [hit("a.txt", "name"), hit("b.txt", "name")],
      [hit("b.txt", "content"), hit("c.txt", "content")],
    );

    expect(merged.map((entry) => entry.name)).toEqual(["a.txt", "b.txt", "c.txt"]);
    expect(merged[0]).toMatchObject({ nameMatch: true, contentMatch: false });
    expect(merged[1]).toMatchObject({ nameMatch: true, contentMatch: true });
    expect(merged[2]).toMatchObject({ nameMatch: false, contentMatch: true });
  });

  it("does not duplicate content-only hits", () => {
    const merged = mergeSearchHits([], [hit("a.txt", "content"), hit("a.txt", "content")]);
    expect(merged).toHaveLength(1);
  });
});

describe("typeGroupCounts", () => {
  it("sums the extensions of a group and keeps other types separate", () => {
    const rows = typeGroupCounts({ docx: 2, doc: 1, pdf: 4, sketch: 3 });
    const documents = rows.find((row) => row.group.id === "documents");
    const other = rows.find((row) => row.group.id === "other");

    expect(documents?.count).toBe(3);
    expect(rows.find((row) => row.group.id === "pdf")?.count).toBe(4);
    expect(other?.count).toBe(3);
  });
});

describe("highlightParts", () => {
  it("marks every case-insensitive occurrence", () => {
    const parts = highlightParts("Brand and brand book", "brand");
    expect(parts.filter((part) => part.match).map((part) => part.text)).toEqual([
      "Brand",
      "brand",
    ]);
  });

  it("returns the plain text for an empty query", () => {
    expect(highlightParts("Brand", "  ")).toEqual([{ text: "Brand", match: false }]);
  });
});

describe("snippetFor", () => {
  it("returns the line around the first match", () => {
    const snippet = snippetFor("first line\nBrand colours are listed here\nlast", "brand");
    expect(snippet).toMatchObject({ match: "Brand" });
    expect(snippet?.before).toBe("");
    expect(snippet?.after).toBe(" colours are listed here");
  });

  it("returns null when the term is not in the text", () => {
    expect(snippetFor("nothing here", "brand")).toBeNull();
  });
});

describe("resultSummary", () => {
  it("uses the total number and the singular for one result", () => {
    expect(resultSummary(1, 1)).toBe("1 result across 1 storage area");
  });

  it("uses the total number and the plural across several storage areas", () => {
    expect(resultSummary(12, 3)).toBe("12 results across 3 storage areas");
  });

  it("does not name a storage area when nothing matched", () => {
    expect(resultSummary(0, 0)).toBe("0 results");
  });
});
