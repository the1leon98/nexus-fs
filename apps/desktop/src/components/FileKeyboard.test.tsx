// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { demoFiles } from "../demo/demoData";
import { FileGrid } from "./FileGrid";
import { FileTable } from "./FileTable";

const files = demoFiles.slice(0, 5);
const target = files[3]!;

function renderGrid(selectedIds: readonly string[], anchorId: string | null) {
  const onOpen = vi.fn();
  const onSelectionChange = vi.fn();
  render(
    <FileGrid
      files={files}
      selectedIds={selectedIds}
      anchorId={anchorId}
      onSelectionChange={onSelectionChange}
      onOpen={onOpen}
      onContextMenu={() => undefined}
    />,
  );
  return {
    onOpen,
    onSelectionChange,
    view: screen.getByRole("list", { name: "Files" }),
  };
}

function renderTable(selectedIds: readonly string[], anchorId: string | null) {
  const onOpen = vi.fn();
  const onSelectionChange = vi.fn();
  const { container } = render(
    <FileTable
      files={files}
      selectedIds={selectedIds}
      anchorId={anchorId}
      sortKey="name"
      sortDirection="asc"
      onSelectionChange={onSelectionChange}
      onSortChange={() => undefined}
      onOpen={onOpen}
      onContextMenu={() => undefined}
    />,
  );
  const view = container.querySelector<HTMLElement>("[tabindex='0']");
  if (view === null) {
    throw new Error("table has no focusable grid");
  }
  return { onOpen, onSelectionChange, view };
}

describe.each([
  ["grid", renderGrid],
  ["table", renderTable],
] as const)("%s keyboard after a view switch", (_name, renderView) => {
  it("Enter opens the selected file, not the first one", () => {
    const { onOpen, view } = renderView([target.id], target.id);
    fireEvent.keyDown(view, { key: "Enter" });
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onOpen).toHaveBeenCalledWith(target);
  });

  it("arrow keys continue from the selected file", () => {
    const { onSelectionChange, view } = renderView([target.id], target.id);
    fireEvent.keyDown(view, {
      key: _name === "grid" ? "ArrowRight" : "ArrowDown",
    });
    expect(onSelectionChange).toHaveBeenLastCalledWith(
      [files[4]!.id],
      files[4]!.id,
    );
  });

  it("Enter without a selection opens nothing", () => {
    const { onOpen, view } = renderView([], null);
    fireEvent.keyDown(view, { key: "Enter" });
    expect(onOpen).not.toHaveBeenCalled();
  });
});
