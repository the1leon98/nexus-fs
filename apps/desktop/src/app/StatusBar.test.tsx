// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { indexLabel } from "./StatusBar";

describe("indexLabel", () => {
  it("shows the time of the last finished run from last_finished_at", () => {
    const finished = new Date(2026, 11, 9, 14, 5).getTime();
    const label = indexLabel({
      known: true,
      scanning: false,
      folders: 4,
      files: 7,
      lastIndexedAt: finished,
    });
    expect(label).toBe("Indexed · 14:05");
  });

  it("shows progress while scanning and keeps the empty state", () => {
    expect(
      indexLabel({ known: true, scanning: true, folders: 1, files: 12, lastIndexedAt: null }),
    ).toBe("Indexing… 12 files");
    expect(
      indexLabel({ known: false, scanning: false, folders: 0, files: 0, lastIndexedAt: null }),
    ).toBe("Not indexed yet");
  });
});
