import { describe, expect, it } from "vitest";
import type { FileEntryDto } from "../generated/protocol";
import { formatModified, folderCardLabels, toExplorerFile, topExtensions } from "./fileRows";

const entry: FileEntryDto = {
  name: "Report.PDF",
  rel_path: "Projects\\Report.PDF",
  kind: "file",
  size: 2048,
  created_at: 1,
  modified_at: new Date(2026, 11, 8, 9, 42).getTime(),
  hidden: false,
  read_only: false,
};

describe("fileRows", () => {
  it("maps a protocol entry to the display row", () => {
    const row = toExplorerFile(entry, new Date(2026, 11, 8, 12, 0));

    expect(row.id).toBe("Projects\\Report.PDF");
    expect(row.kind).toBe("pdf");
    expect(row.icon).toBe("pdf");
    expect(row.sizeLabel).toBe("2 KB");
    expect(row.modifiedLabel).toBe("Today, 09:42");
    expect(row.protocolKind).toBe("file");
  });

  it("uses a neutral icon for unknown extensions", () => {
    const row = toExplorerFile({ ...entry, name: "notes.unknown", size: null }, new Date());
    expect(row.icon).toBe("txt");
    expect(row.sizeLabel).toBe("—");
  });

  it("formats older timestamps with a date", () => {
    expect(formatModified(new Date(2026, 10, 28, 10, 0).getTime(), new Date(2026, 11, 8))).toBe(
      "28 Nov 2026",
    );
  });

  it("returns the two most common extensions", () => {
    expect(topExtensions(["a.PDF", "b.pdf", "c.docx", "d", "e.DOCX", "f.docx"])).toEqual([
      "DOCX",
      "PDF",
    ]);
  });

  it("returns empty card labels when a folder has no files", () => {
    expect(folderCardLabels(["folder-only"])).toEqual(["", ""]);
    expect(folderCardLabels(["a.png", "b.png", "c.txt"])).toEqual(["PNG", "TXT"]);
  });
});
