import { describe, expect, it } from "vitest";
import { splitFileName } from "./fileList";
import { showHidden } from "./visibleText";

describe("showHidden", () => {
  it("marks characters that change the reading direction or are invisible", () => {
    expect(showHidden("report\u202Etxt.bat")).toBe("report[U+202E]txt.bat");
    expect(showHidden("a\u200Bb\u2066c\uFEFF")).toBe("a[U+200B]b[U+2066]c[U+FEFF]");
  });

  it("leaves ordinary text of every language alone", () => {
    for (const text of ["Größe 文件 отчёт.txt", "تقرير.pdf", "👨\u200D👩\u200D👧.png", "a\n\tb"]) {
      expect(showHidden(text)).toBe(text);
    }
  });

  it("shows the real extension of a file name", () => {
    expect(splitFileName("report\u202Etxt.bat")).toEqual({
      base: "report[U+202E]txt",
      extension: ".bat",
    });
  });
});
