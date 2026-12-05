// @vitest-environment jsdom
import { fireEvent, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import { ExplorerPage } from "./Explorer";

function renderExplorer() {
  const onCloseDetails = vi.fn();
  renderWithWorkspace(<ExplorerPage detailsOpen onCloseDetails={onCloseDetails} />);
  return { onCloseDetails };
}

function rowFor(name: string): HTMLElement {
  const row = screen.getByTitle(name).closest<HTMLElement>('[role="row"]');
  if (!row) {
    throw new Error(`No row found for ${name}`);
  }
  return row;
}

describe("ExplorerPage", () => {
  it("renders the folder header, four folder cards and the file table", () => {
    renderExplorer();

    expect(screen.getByRole("heading", { name: "Brand Refresh 2026" })).toBeTruthy();
    expect(screen.getByText("Folders")).toBeTruthy();
    expect(screen.getByText("Files in this folder")).toBeTruthy();
    expect(screen.getByRole("grid", { name: "Files" })).toBeTruthy();
    expect(screen.getAllByRole("row")).toHaveLength(15);
    expect(screen.getByRole("complementary", { name: "Details" })).toBeTruthy();
  });

  it("starts with the two-file selection shown in the approved screen", () => {
    renderExplorer();
    const details = screen.getByRole("complementary", { name: "Details" });

    expect(rowFor("Brand Guidelines v4.docx").getAttribute("aria-selected")).toBe("true");
    expect(rowFor("Copy Deck Website.docx").getAttribute("aria-selected")).toBe("true");
    expect(within(details).getByText(/2 files selected · 3\.0 MB total/)).toBeTruthy();
  });

  it("switches between list and grid views", () => {
    renderExplorer();

    fireEvent.click(screen.getByRole("button", { name: "Grid" }));
    expect(screen.getByRole("list", { name: "Files" })).toBeTruthy();
    expect(screen.getAllByRole("listitem")).toHaveLength(14);

    fireEvent.click(screen.getByRole("button", { name: "List" }));
    expect(screen.getByRole("grid", { name: "Files" })).toBeTruthy();
  });

  it("sorts by a column and toggles the direction", () => {
    renderExplorer();

    fireEvent.click(screen.getByRole("button", { name: "Name" }));
    expect(screen.getAllByRole("row")[1]?.textContent).toContain("Press Kit 2026.zip");

    fireEvent.click(screen.getByRole("button", { name: "Name" }));
    expect(screen.getAllByRole("row")[1]?.textContent).toContain("Brand Book.pdf");
  });

  it("selects rows with click, Ctrl and Shift and shows the last one in the details panel", () => {
    renderExplorer();
    const details = screen.getByRole("complementary", { name: "Details" });

    fireEvent.click(rowFor("Campaign Brief Q1.pdf"));
    expect(rowFor("Campaign Brief Q1.pdf").getAttribute("aria-selected")).toBe("true");
    expect(within(details).getByText("Campaign Brief Q1.pdf")).toBeTruthy();

    fireEvent.click(rowFor("color-tokens.json"), { ctrlKey: true });
    expect(within(details).getByText(/2 files selected/)).toBeTruthy();

    fireEvent.click(rowFor("Brand Book.pdf"));
    fireEvent.click(rowFor("Budget Overview.xlsx"), { shiftKey: true });
    expect(within(details).getByText(/3 files selected/)).toBeTruthy();
  });

  it("supports arrow keys, Enter and Ctrl+A", () => {
    renderExplorer();
    const grid = screen.getByRole("grid", { name: "Files" });

    // The table opens with the two-file selection from the approved screen; two presses move
    // the active row from the first entry to Budget Overview.xlsx.
    fireEvent.keyDown(grid, { key: "ArrowDown" });
    fireEvent.keyDown(grid, { key: "ArrowDown" });
    expect(rowFor("Budget Overview.xlsx").getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(grid, { key: "Enter" });
    expect(screen.getByRole("status").textContent).toContain("Available in a later version");

    fireEvent.keyDown(grid, { key: "a", ctrlKey: true });
    expect(screen.getByRole("complementary", { name: "Details" }).textContent).toContain(
      "14 files selected",
    );
  });

  it("opens file and folder context menus and closes them with Escape", () => {
    renderExplorer();

    fireEvent.click(screen.getByRole("button", { name: "Actions for Campaign Brief Q1.pdf" }));
    const fileMenu = screen.getByRole("menu", { name: "File actions" });
    fireEvent.click(within(fileMenu).getByRole("menuitem", { name: /Rename/ }));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("Available in a later version");

    fireEvent.contextMenu(screen.getByRole("button", { name: /Logos/ }), {
      clientX: 80,
      clientY: 120,
    });
    expect(screen.getByRole("menu", { name: "Folder actions" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("changes and undoes a folder color locally", () => {
    renderExplorer();
    const folder = screen.getByRole("button", { name: /Logos/ });
    expect(folder.getAttribute("data-folder-color")).toBe("red");

    fireEvent.contextMenu(folder, { clientX: 80, clientY: 120 });
    fireEvent.click(screen.getByRole("button", { name: "Folder color Blue" }));

    expect(screen.getByRole("button", { name: /Logos/ }).getAttribute("data-folder-color")).toBe(
      "blue",
    );
    expect(screen.getByRole("status").textContent).toContain("Folder color updated");

    fireEvent.click(screen.getByRole("button", { name: /Undo/ }));
    expect(screen.getByRole("button", { name: /Logos/ }).getAttribute("data-folder-color")).toBe(
      "red",
    );
  });

  it("closes the details panel through its close button", () => {
    const { onCloseDetails } = renderExplorer();
    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    expect(onCloseDetails).toHaveBeenCalledTimes(1);
  });
});
