import { describe, expect, it } from "vitest";
import {
  IMAGE_PREVIEW_BYTES,
  SVG_PREVIEW_BYTES,
  TEXT_PREVIEW_BYTES,
  imageDataUrl,
  isBase64,
  isTextEncoding,
  previewPlanFor,
} from "./preview";

const MiB = 1024 * 1024;

describe("preview plans", () => {
  it("reads known text files as text and probes unknown extensions", () => {
    expect(previewPlanFor("notes.md", 2048)).toEqual({
      kind: "text",
      encoding: "auto",
      maxBytes: TEXT_PREVIEW_BYTES,
      probe: false,
    });
    expect(previewPlanFor("page.html", 2048)).toMatchObject({ kind: "text", probe: false });
    expect(previewPlanFor("LICENSE", 2048)).toMatchObject({ kind: "text", probe: true });
  });

  it("never reads PDF or Office files as text", () => {
    expect(previewPlanFor("Campaign Brief.pdf", 1024)).toEqual({ kind: "unsupported" });
    expect(previewPlanFor("Brand Guidelines.docx", 1024)).toEqual({ kind: "unsupported" });
  });

  it("treats raster images as data-URL images up to 8 MiB", () => {
    expect(previewPlanFor("photo.JPG", 2 * MiB)).toEqual({
      kind: "image",
      encoding: "base64",
      maxBytes: IMAGE_PREVIEW_BYTES,
      mime: "image/jpeg",
    });
    expect(previewPlanFor("hero.png", 9 * MiB)).toEqual({
      kind: "too-large",
      limitBytes: IMAGE_PREVIEW_BYTES,
    });
  });

  it("limits SVG to 1 MiB and still returns it as an image", () => {
    expect(previewPlanFor("logo.svg", 4096)).toEqual({
      kind: "image",
      encoding: "base64",
      maxBytes: SVG_PREVIEW_BYTES,
      mime: "image/svg+xml",
    });
    expect(previewPlanFor("logo.svg", 2 * MiB)).toEqual({
      kind: "too-large",
      limitBytes: SVG_PREVIEW_BYTES,
    });
  });
});

describe("preview helpers", () => {
  it("accepts only text encodings for the text preview", () => {
    expect(isTextEncoding("utf8")).toBe(true);
    expect(isTextEncoding("utf16le")).toBe(true);
    expect(isTextEncoding("base64")).toBe(false);
  });

  it("accepts strict Base64 only", () => {
    expect(isBase64("aGVsbG8=")).toBe(true);
    expect(isBase64("")).toBe(false);
    expect(isBase64("not base64!")).toBe(false);
    expect(isBase64("<svg/>")).toBe(false);
  });

  it("builds data URLs for images and rejects other URLs", () => {
    expect(imageDataUrl("image/png", "aGVsbG8=")).toBe("data:image/png;base64,aGVsbG8=");
    expect(imageDataUrl("text/html", "aGVsbG8=")).toBeNull();
    expect(imageDataUrl("image/png", "http://example.test/a.png")).toBeNull();
  });
});
