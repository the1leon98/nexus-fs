// @vitest-environment jsdom
import { render, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchHit } from "../lib/search";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

import { ContentSnippet } from "./Search";

function contentHit(relPath: string, modifiedAt: number): SearchHit {
  return {
    kind: "file",
    match: "content",
    modified_at: modifiedAt,
    name: relPath,
    rel_path: relPath,
    root_id: "root-snippet",
    size: 10,
    nameMatch: false,
    contentMatch: true,
  };
}

function readResult(content: string) {
  return { encoding: "utf8", content, bytes_read: content.length, eof: true };
}

describe("ContentSnippet", () => {
  beforeEach(() => {
    nexusCall.mockReset();
  });

  it("shows no context line when the first 64 KiB contain no match", async () => {
    nexusCall.mockResolvedValue(readResult("nothing to see here"));
    const { container } = render(
      <ContentSnippet hit={contentHit("no-match.txt", 1)} query="brand" />,
    );
    await waitFor(() => expect(nexusCall).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(
        container.querySelector('[data-snippet="no-match.txt"]'),
      ).toBeNull(),
    );
  });

  it("reads the file again after it changed", async () => {
    nexusCall.mockResolvedValueOnce(readResult("old brand line"));
    const first = render(
      <ContentSnippet hit={contentHit("changed.txt", 1)} query="brand" />,
    );
    await waitFor(() =>
      expect(first.container.textContent).toContain("old brand line"),
    );
    first.unmount();

    nexusCall.mockResolvedValueOnce(readResult("new brand line"));
    const second = render(
      <ContentSnippet hit={contentHit("changed.txt", 2)} query="brand" />,
    );
    await waitFor(() =>
      expect(second.container.textContent).toContain("new brand line"),
    );
    expect(nexusCall).toHaveBeenCalledTimes(2);
  });
});
