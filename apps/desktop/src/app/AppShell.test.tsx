// @vitest-environment jsdom
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "./AppShell";
import { SIDEBAR_STORAGE_KEY } from "./sidebarState";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: vi.fn(),
    toggleMaximize: vi.fn(),
    close: vi.fn(),
  }),
}));

function setWindowWidth(width: number) {
  Object.defineProperty(window, "innerWidth", {
    configurable: true,
    writable: true,
    value: width,
  });
  fireEvent(window, new Event("resize"));
}

/**
 * Renders the shell and waits until its asynchronous core fixtures have arrived.
 *
 * Every wait polls for the concrete element that the test needs instead of sleeping for a fixed
 * time, so a slow machine only delays the test and never makes it fail on a race.
 */
async function renderShell() {
  const view = render(<AppShell />);
  await screen.findByText("NEXUS FS");
  await screen.findByText("4 folders · 5 files here");
  await screen.findByText("Not indexed yet");
  return view;
}

beforeEach(() => {
  vi.stubEnv("VITE_NEXUS_MOCK", "1");
  window.localStorage.clear();
  setWindowWidth(1440);
});

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("AppShell", () => {
  it("renders title bar, rail, sidebar, toolbar and status bar", async () => {
    await renderShell();

    expect(await screen.findByText("NEXUS FS")).toBeTruthy();
    expect(screen.getByRole("navigation", { name: "Primary" })).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toBeTruthy();
    expect(screen.getAllByText("Projects (D:)").length).toBeGreaterThan(0);
    expect(screen.getByRole("navigation", { name: "Breadcrumb" })).toBeTruthy();
    expect(screen.getByRole("searchbox", { name: "Search files and content" })).toBeTruthy();
    expect(await screen.findByText("4 folders · 5 files here")).toBeTruthy();
    expect(await screen.findByText("Not indexed yet")).toBeTruthy();

    const explorer = screen.getByRole("button", { name: "Explorer" });
    expect(explorer.getAttribute("aria-current")).toBe("page");
  });

  it("navigates between all six areas and walks the route history", async () => {
    await renderShell();

    const rail = screen.getByRole("navigation", { name: "Primary" });
    fireEvent.click(within(rail).getByRole("button", { name: "Search" }));
    expect(screen.getByRole("heading", { name: "Search" })).toBeTruthy();
    expect(
      within(screen.getByRole("navigation", { name: "Primary" }))
        .getByRole("button", { name: "Search" })
        .getAttribute("aria-current"),
    ).toBe("page");

    fireEvent.click(screen.getByRole("button", { name: "Home" }));
    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("heading", { name: "Search" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Forward" }));
    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();

    for (const [button, heading] of [
      ["AI Workspace", "AI Workspace"],
      ["Activity", "Activity"],
      ["Settings", "Settings"],
      ["Explorer", "Projects (D:)"],
    ] as const) {
      fireEvent.click(screen.getByRole("button", { name: button }));
      expect(screen.getByRole("heading", { name: heading })).toBeTruthy();
    }
  });

  it("collapses the sidebar, persists the choice and restores it after a remount", async () => {
    const first = await renderShell();
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Toggle sidebar" }));
    expect(screen.queryByRole("complementary", { name: "Sidebar" })).toBeNull();
    expect(window.localStorage.getItem(SIDEBAR_STORAGE_KEY)).toBe("false");

    first.unmount();
    await renderShell();
    expect(screen.queryByRole("complementary", { name: "Sidebar" })).toBeNull();

    fireEvent.keyDown(window, { key: "b", ctrlKey: true });
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toBeTruthy();
    expect(window.localStorage.getItem(SIDEBAR_STORAGE_KEY)).toBe("true");
  });

  it("opens the search page and focuses its field with Ctrl+K", async () => {
    await renderShell();
    const toolbarSearch = screen.getByRole("searchbox", { name: "Search files and content" });
    expect(document.activeElement).not.toBe(toolbarSearch);

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(screen.getByRole("heading", { name: "Search" })).toBeTruthy();
    const pageSearch = await screen.findByRole("searchbox", { name: "Search query" });
    expect(document.activeElement).toBe(pageSearch);
  });

  it("shows the page name in the toolbar outside the explorer", async () => {
    await renderShell();
    const breadcrumb = screen.getByRole("navigation", { name: "Breadcrumb" });
    expect(breadcrumb.textContent).toContain("Projects (D:)");

    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(breadcrumb.textContent).toContain("Search");
    expect(breadcrumb.textContent).not.toContain("Projects (D:)");

    fireEvent.click(screen.getByRole("button", { name: "Home" }));
    expect(breadcrumb.textContent).toContain("Home");
    expect(breadcrumb.textContent).not.toContain("Search");
  });

  it("hides sidebar and details panel on narrow windows", async () => {
    await renderShell();
    expect(screen.getByRole("complementary", { name: "Details" })).toBeTruthy();

    setWindowWidth(1000);
    expect(screen.queryByRole("complementary", { name: "Sidebar" })).toBeNull();
    expect(screen.queryByRole("complementary", { name: "Details" })).toBeNull();

    setWindowWidth(1300);
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Details" })).toBeTruthy();
  });

  it("keeps the selection counter in sync with the real file list", async () => {
    await renderShell();
    expect(screen.queryByText(/selected/)).toBeNull();

    const campaign = screen.getByTitle("Campaign Brief Q1.pdf").closest<HTMLElement>('[role="row"]');
    if (!campaign) {
      throw new Error("Campaign Brief row missing");
    }
    fireEvent.click(campaign);
    expect(screen.getByText("1 selected · 1.1 MB")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Activity" }));
    expect(screen.queryByText(/selected/)).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Explorer" }));
    expect(screen.queryByText(/selected/)).toBeNull();
  });
});
