// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { StatusBar } from "../app/StatusBar";
import { OperationsProvider } from "../data/useOperations";
import { ApprovalsProvider } from "../data/useApprovals";
import { UiDataProvider } from "../app/uiData";
import { WorkspaceProvider } from "../app/workspace";
import { ExplorerPage } from "./Explorer";

/**
 * Ctrl+A in a folder whose listing is larger than one page (S6-00).
 *
 * The fixture transport answers `files.list` with 1200 files and a cursor, so the Explorer loads
 * 500 rows. The selection must still cover the whole folder, and an action above the 1000-entry
 * limit must show the hint without sending anything.
 *
 * The mock reads `?mock-bulk-files=` when it is loaded, therefore this file sets the URL before
 * the first call and renders nothing else first.
 */
window.history.replaceState({}, "", "/?mock-bulk-files=1200");

vi.stubEnv("VITE_NEXUS_MOCK", "1");

beforeEach(() => {
  window.localStorage.clear();
});

function renderExplorerWithStatusBar() {
  return render(
    <WorkspaceProvider>
      <UiDataProvider>
        <OperationsProvider>
          <ApprovalsProvider>
            <ExplorerPage
              detailsOpen
              onCloseDetails={vi.fn()}
              onOpenDetails={vi.fn()}
            />
            <StatusBar />
          </ApprovalsProvider>
        </OperationsProvider>
      </UiDataProvider>
    </WorkspaceProvider>,
  );
}

describe("Ctrl+A in a large folder", () => {
  it("counts every entry of the folder and stops an action above the limit", async () => {
    renderExplorerWithStatusBar();

    const grid = await screen.findByRole("grid", { name: "Files" });
    await screen.findAllByText("1200 files · 0 folders here");
    // One page of 500 rows was loaded; the folder has 1200 files.
    expect(grid.getAttribute("aria-rowcount")).toBe("501");

    fireEvent.keyDown(grid, { key: "a", ctrlKey: true });

    const statusBar = screen.getByRole("contentinfo");
    expect(statusBar.textContent).toContain("1200 selected");
    // The rows of the folder were not loaded to count them.
    expect(grid.getAttribute("aria-rowcount")).toBe("501");

    // Deleting more than 1000 entries is refused before anything is sent.
    fireEvent.keyDown(window, { key: "Delete" });
    expect(await screen.findByRole("status")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain(
      "At most 1000 entries can be changed in one operation. Nothing was sent.",
    );
    expect(
      screen.queryByRole("dialog", { name: "Move to the recycle bin?" }),
    ).toBeNull();
  });
});
