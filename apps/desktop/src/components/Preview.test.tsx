// @vitest-environment jsdom
import { render, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "../demo/demoData";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

import { Preview } from "./Preview";

function file(name: string, sizeBytes: number): FileEntry {
  return {
    id: name,
    name,
    kind: "code",
    icon: "html",
    modifiedIso: new Date(0).toISOString(),
    modifiedLabel: "Today, 09:00",
    sizeBytes,
    sizeLabel: "1 KB",
    tags: [],
  };
}

function readResult(content: string, encoding: string, truncated = false) {
  return {
    content,
    encoding,
    hash: null,
    next_offset: content.length,
    total_size: content.length,
    truncated,
  };
}

describe("Preview", () => {
  beforeEach(() => {
    nexusCall.mockReset();
  });

  it("shows HTML with a script tag as plain text and never as markup", async () => {
    const html = '<p>Hello</p><script>window.alert("x")</script>';
    nexusCall.mockResolvedValue(readResult(html, "utf8"));
    const { container } = render(<Preview rootId="root-1" file={file("page.html", html.length)} />);

    await waitFor(() => expect(container.querySelector('[data-preview="text"]')).toBeTruthy());
    expect(container.querySelector("script")).toBeNull();
    expect(container.textContent).toContain(html);
  });

  it("shows an SVG with a script only through an img data URL", async () => {
    const svg = '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>';
    const base64 = btoa(svg);
    nexusCall.mockResolvedValue(readResult(base64, "base64"));
    const { container } = render(<Preview rootId="root-1" file={file("logo.svg", 500)} />);

    const image = await waitFor(() => {
      const found = container.querySelector("img");
      expect(found).toBeTruthy();
      return found!;
    });
    expect(image.getAttribute("src")).toBe(`data:image/svg+xml;base64,${base64}`);
    expect(container.querySelector("script")).toBeNull();
  });

  it("shows a notice instead of reading an image above the limit", async () => {
    const { container } = render(
      <Preview rootId="root-1" file={file("photo.png", 9 * 1024 * 1024)} />,
    );

    await waitFor(() =>
      expect(container.textContent).toContain("Too large to preview (limit 8 MB)."),
    );
    expect(nexusCall).not.toHaveBeenCalled();
  });

  it("shows no preview for a probed binary file", async () => {
    nexusCall.mockResolvedValue(readResult("AAECAw==", "base64"));
    const { container } = render(<Preview rootId="root-1" file={file("archive.bin", 4096)} />);

    await waitFor(() => expect(container.textContent).toContain("No preview for this file type."));
    expect(container.querySelector('[data-preview="image"]')).toBeNull();
    expect(container.querySelector("pre")).toBeNull();
  });

  it("mentions that text stopped after the first 64 KiB", async () => {
    nexusCall.mockResolvedValue(readResult("x".repeat(20), "utf8", true));
    const { container } = render(<Preview rootId="root-1" file={file("big.log", 200_000)} />);

    await waitFor(() => expect(container.querySelector("pre")).toBeTruthy());
    expect(container.textContent).toContain("Showing the first 64 KB.");
  });
});
