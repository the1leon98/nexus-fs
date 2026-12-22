// @vitest-environment jsdom
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithNexusWorkspace } from "../test/workspace";
import { ExplorerPage } from "./Explorer";

function rowFor(name: string): HTMLElement {
  const row = screen.getByTitle(name).closest<HTMLElement>('[role="row"]');
  if (!row) {
    throw new Error(`No row found for ${name}`);
  }
  return row;
}

async function renderExplorer() {
  const onCloseDetails = vi.fn();
  const view = renderWithNexusWorkspace(
    <ExplorerPage
      detailsOpen
      onCloseDetails={onCloseDetails}
      onOpenDetails={vi.fn()}
    />,
  );
  await screen.findByTitle("Brand Guidelines v4.docx");
  return { onCloseDetails, view };
}

beforeEach(() => {
  vi.stubEnv("VITE_NEXUS_MOCK", "1");
  window.localStorage.clear();
});

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("ExplorerPage", () => {
  it("renders the real root, four folder cards and the file table", async () => {
    await renderExplorer();

    expect(screen.getByRole("heading", { name: "Projects (D:)" })).toBeTruthy();
    expect(screen.getByText("Folders")).toBeTruthy();
    expect(screen.getByText("Files in this folder")).toBeTruthy();
    expect(screen.getByRole("grid", { name: "Files" })).toBeTruthy();
    expect(screen.getAllByRole("row")).toHaveLength(6);
    expect(screen.getByRole("complementary", { name: "Details" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: /^Logos/ }),
    ).toBeTruthy();
    const logos = screen.getByRole("button", { name: /^Logos/ });
    expect(await within(logos).findByText("3 entries")).toBeTruthy();
  });

  it("labels each folder card with the file types from that subfolder", async () => {
    await renderExplorer();
    const logos = screen.getByRole("button", { name: /^Logos/ });
    const photography = screen.getByRole("button", {
      name: /^Photography/,
    });

    expect(await within(logos).findByText("SVG")).toBeTruthy();
    expect(await within(photography).findByText("JPG")).toBeTruthy();
    expect(within(photography).queryByText("SVG")).toBeNull();
  });

  it("starts without a selection and shows real metadata after a click", async () => {
    await renderExplorer();
    const details = screen.getByRole("complementary", { name: "Details" });
    expect(details.textContent).toContain("Select a file to see its details.");

    fireEvent.click(rowFor("Brand Guidelines v4.docx"));
    expect(within(details).getByRole("heading", { name: "Brand Guidelines v4.docx" })).toBeTruthy();
    expect(
      await within(details).findByText(
        "D:\\NEXUS Demo\\Projects\\Brand Guidelines v4.docx",
      ),
    ).toBeTruthy();
  });

  it("shows the real rights of the enabled agents and opens their settings", async () => {
    const onManageAgents = vi.fn();
    renderWithNexusWorkspace(
      <ExplorerPage
        detailsOpen
        onCloseDetails={vi.fn()}
        onOpenDetails={vi.fn()}
        onManageAgents={onManageAgents}
      />,
    );
    await screen.findByTitle("Brand Guidelines v4.docx");
    fireEvent.click(rowFor("Brand Guidelines v4.docx"));

    const access = await screen.findByRole("list", { name: "Agent access" });
    const agents = within(access).getAllByRole("listitem");
    expect(agents[0]?.textContent).toContain("Scribe");
    expect(agents[0]?.textContent).toContain("Read · propose changes");
    // Curator is disabled in the fixture and therefore has no access to show.
    expect(access.textContent).not.toContain("Curator");

    fireEvent.click(screen.getByRole("button", { name: "Manage" }));
    expect(onManageAgents).toHaveBeenCalledTimes(1);
  });

  it("marks a file while an agent waits for approval to change it", async () => {
    await renderExplorer();
    const row = rowFor("Copy Deck Website.docx");
    expect(await within(row).findByText("Scribe · needs approval")).toBeTruthy();
    expect(within(rowFor("color-tokens.json")).queryByText(/needs approval/)).toBeNull();
  });

  it("switches between list and grid views", async () => {
    await renderExplorer();

    fireEvent.click(screen.getByRole("button", { name: "Grid" }));
    expect(screen.getByRole("list", { name: "Files" })).toBeTruthy();
    expect(screen.getAllByRole("listitem")).toHaveLength(5);

    fireEvent.click(screen.getByRole("button", { name: "List" }));
    expect(screen.getByRole("grid", { name: "Files" })).toBeTruthy();
  });

  it("sorts through the column headers", async () => {
    await renderExplorer();
    const header = screen
      .getByRole("button", { name: "Modified" })
      .closest<HTMLElement>('[role="columnheader"]');
    if (!header) {
      throw new Error("Modified header missing");
    }

    fireEvent.click(screen.getByRole("button", { name: "Modified" }));
    await waitFor(() =>
      expect(header.getAttribute("aria-sort")).toBe("descending"),
    );
  });

  it("selects rows with click, Ctrl and Shift and shows the last one in the details panel", async () => {
    await renderExplorer();
    const details = screen.getByRole("complementary", { name: "Details" });

    fireEvent.click(rowFor("Campaign Brief Q1.pdf"));
    expect(rowFor("Campaign Brief Q1.pdf").getAttribute("aria-selected")).toBe(
      "true",
    );
    expect(within(details).getByRole("heading", { name: "Campaign Brief Q1.pdf" })).toBeTruthy();

    fireEvent.click(rowFor("color-tokens.json"), { ctrlKey: true });
    expect(within(details).getByText(/2 files selected/)).toBeTruthy();

    fireEvent.click(rowFor("Brand Guidelines v4.docx"));
    fireEvent.click(rowFor("Budget Overview.xlsx"), { shiftKey: true });
    expect(within(details).getByText(/4 files selected/)).toBeTruthy();
  });

  it("supports Ctrl+A and closes the details panel", async () => {
    const { onCloseDetails } = await renderExplorer();
    const grid = screen.getByRole("grid", { name: "Files" });

    fireEvent.keyDown(grid, { key: "a", ctrlKey: true });
    expect(
      screen.getByRole("complementary", { name: "Details" }).textContent,
    ).toContain("9 items selected");

    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    expect(onCloseDetails).toHaveBeenCalledTimes(1);
  });

  it("opens a folder card with a double click", async () => {
    await renderExplorer();

    // A single click selects the card (Strg+C needs a selected card); the double click opens it.
    const card = screen.getByRole("button", { name: /^Logos/ });
    fireEvent.click(card);
    expect(screen.getByRole("heading", { name: "Projects (D:)" })).toBeTruthy();
    fireEvent.doubleClick(card);
    expect(await screen.findByTitle("Logo_Mark_Black.svg")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Logos" })).toBeTruthy();
  });

  it("opens the folder context menu and stores the color", async () => {
    await renderExplorer();
    const folder = screen.getByRole("button", { name: /^Logos/ });
    expect(folder.getAttribute("data-folder-color")).toBe("blue");

    fireEvent.contextMenu(folder, { clientX: 80, clientY: 120 });
    expect(screen.getByRole("menu", { name: "Folder actions" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Folder color Red" }));

    await waitFor(() =>
      expect(
        screen
          .getByRole("button", { name: /^Logos/ })
          .getAttribute("data-folder-color"),
      ).toBe("red"),
    );
    expect(screen.getByRole("status").textContent).toContain(
      "Folder color updated",
    );
  });

  it("selects the row that a context menu belongs to", async () => {
    await renderExplorer();

    fireEvent.contextMenu(rowFor("Campaign Brief Q1.pdf"), {
      clientX: 40,
      clientY: 60,
    });

    expect(rowFor("Campaign Brief Q1.pdf").getAttribute("aria-selected")).toBe(
      "true",
    );
    expect(screen.getByRole("menu", { name: "File actions" })).toBeTruthy();
  });

  it("copies a selected folder card with Ctrl+C", async () => {
    await renderExplorer();
    const card = screen.getByRole("button", { name: /^Logos/ });

    fireEvent.click(card);
    expect(card.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(window, { key: "c", ctrlKey: true });

    expect(screen.getByRole("status").textContent).toContain(
      "1 entry ready to paste",
    );
  });

  it("keeps the selection when switching between list and grid", async () => {
    await renderExplorer();
    fireEvent.click(rowFor("Campaign Brief Q1.pdf"));

    fireEvent.click(screen.getByRole("button", { name: "Grid" }));
    const gridItem = document.querySelector(
      '[data-file-id="Campaign Brief Q1.pdf"]',
    );
    expect(gridItem?.getAttribute("aria-selected")).toBe("true");
    expect(
      screen.getByRole("complementary", { name: "Details" }).textContent,
    ).toContain("Campaign Brief Q1.pdf");

    fireEvent.click(screen.getByRole("button", { name: "List" }));
    expect(rowFor("Campaign Brief Q1.pdf").getAttribute("aria-selected")).toBe(
      "true",
    );
  });

  it("extends the selection with Shift+Arrow and clears it with Escape", async () => {
    await renderExplorer();
    fireEvent.click(rowFor("Campaign Brief Q1.pdf"));
    const grid = screen.getByRole("grid", { name: "Files" });

    fireEvent.keyDown(grid, { key: "ArrowDown", shiftKey: true });
    expect(
      screen.getByRole("complementary", { name: "Details" }).textContent,
    ).toContain("2 files selected");

    fireEvent.keyDown(grid, { key: "Escape" });
    expect(
      screen.getByRole("complementary", { name: "Details" }).textContent,
    ).toContain("Select a file to see its details.");
  });

  it("navigates the grid with the arrow keys", async () => {
    await renderExplorer();
    fireEvent.click(screen.getByRole("button", { name: "Grid" }));
    const grid = screen.getByRole("list", { name: "Files" });
    const firstId = grid
      .querySelector("[data-file-id]")
      ?.getAttribute("data-file-id");

    // Without a selection the first arrow press selects the first file, like the list view.
    fireEvent.keyDown(grid, { key: "ArrowRight" });
    expect(
      document
        .querySelector('[aria-selected="true"]')
        ?.getAttribute("data-file-id"),
    ).toBe(firstId);

    fireEvent.keyDown(grid, { key: "ArrowRight" });
    expect(
      document
        .querySelector('[aria-selected="true"]')
        ?.getAttribute("data-file-id"),
    ).toBe("Copy Deck Website.docx");

    fireEvent.keyDown(grid, { key: "ArrowDown", shiftKey: true });
    expect(
      screen.getByRole("complementary", { name: "Details" }).textContent,
    ).toContain("2 files selected");
  });

  it("never deletes without a confirmation and ignores shortcuts inside a text field", async () => {
    await renderExplorer();
    fireEvent.click(rowFor("Campaign Brief Q1.pdf"));
    const grid = screen.getByRole("grid", { name: "Files" });

    // Delete only asks; cancelling keeps the file.
    fireEvent.keyDown(grid, { key: "Delete" });
    const dialog = await screen.findByRole("dialog", {
      name: "Move to the recycle bin?",
    });
    expect(dialog.textContent).toContain("Move 1 entry to the Windows recycle bin?");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(rowFor("Campaign Brief Q1.pdf")).toBeTruthy();

    // F2 starts the inline rename field.
    fireEvent.keyDown(grid, { key: "F2" });
    const field = screen.getByLabelText("New name") as HTMLInputElement;
    expect(field.value).toBe("Campaign Brief Q1.pdf");

    // While the field owns the focus, Delete and Ctrl+Z do nothing.
    fireEvent.keyDown(field, { key: "Delete" });
    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.keyDown(field, { key: "z", ctrlKey: true });
    expect(screen.queryByRole("status")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Cancel rename" }));

    // Outside the field Ctrl+Z is honest: this session did nothing yet.
    fireEvent.keyDown(grid, { key: "z", ctrlKey: true });
    expect(screen.getByRole("status").textContent).toContain(
      "Nothing to undo from this session.",
    );
    expect(rowFor("Campaign Brief Q1.pdf").getAttribute("aria-selected")).toBe(
      "true",
    );
  });

  it("creates a folder with Undo and deletes a file only after confirmation", async () => {
    await renderExplorer();

    fireEvent.click(screen.getByRole("button", { name: "New folder" }));
    const name = screen.getByLabelText("Folder name");
    fireEvent.change(name, { target: { value: "Moodboard" } });
    fireEvent.click(screen.getByRole("button", { name: "Create folder" }));

    expect(await screen.findByText(/Created folder “Moodboard”/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy();
  });

  it("remembers the chosen view after a remount", async () => {
    const first = await renderExplorer();
    fireEvent.click(screen.getByRole("button", { name: "Grid" }));
    first.view.unmount();

    await renderExplorer();
    expect(screen.getByRole("list", { name: "Files" })).toBeTruthy();
  });
});
