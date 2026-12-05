// @vitest-environment jsdom
import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "./AppShell";
import { SIDEBAR_STORAGE_KEY } from "./sidebarState";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: vi.fn(),
    toggleMaximize: vi.fn(),
    close: vi.fn(),
  }),
}));

vi.mock("../lib/nexus", () => ({
  nexusCall: vi.fn(() =>
    Promise.resolve({
      protocol_version: "1.0",
      server_version: "0.1.0",
      uptime_ms: 1000,
      roots_online: 0,
      roots_total: 0,
    }),
  ),
}));

function setWindowWidth(width: number) {
  Object.defineProperty(window, "innerWidth", {
    configurable: true,
    writable: true,
    value: width,
  });
  fireEvent(window, new Event("resize"));
}

/** Renders the shell and waits for the asynchronous core status line. */
async function renderShell() {
  const view = render(<AppShell />);
  await screen.findByText("Protocol 1.0");
  return view;
}

beforeEach(() => {
  window.localStorage.clear();
  setWindowWidth(1440);
});

describe("AppShell", () => {
  it("renders title bar, rail, sidebar, toolbar and status bar", async () => {
    await renderShell();

    expect(screen.getByText("NEXUS FS")).toBeTruthy();
    expect(screen.getByRole("navigation", { name: "Primary" })).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toBeTruthy();
    expect(screen.getByRole("navigation", { name: "Breadcrumb" })).toBeTruthy();
    expect(screen.getByRole("searchbox", { name: "Search files and content" })).toBeTruthy();
    expect(screen.getByText("4 folders · 14 files here · 40 in total")).toBeTruthy();
    expect(screen.getByText("Index up to date · 184,212 files")).toBeTruthy();

    const explorer = screen.getByRole("button", { name: "Explorer" });
    expect(explorer.getAttribute("aria-current")).toBe("page");
  });

  it("navigates between all six areas and walks the route history", async () => {
    await renderShell();

    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(screen.getByRole("heading", { name: "Search" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Search" }).getAttribute("aria-current")).toBe("page");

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
      ["Explorer", "Brand Refresh 2026"],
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

  it("focuses the search field with Ctrl+K", async () => {
    await renderShell();
    const search = screen.getByRole("searchbox", { name: "Search files and content" });
    expect(document.activeElement).not.toBe(search);

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(document.activeElement).toBe(search);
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

  it("opens Activity from the approval counter in the status bar", async () => {
    await renderShell();

    fireEvent.click(screen.getByRole("button", { name: "3 awaiting approval" }));
    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
  });

  it("keeps the folder, selection and approval counters in sync with the demo state", async () => {
    await renderShell();

    expect(screen.getByText("4 folders · 14 files here · 40 in total")).toBeTruthy();
    expect(await screen.findByText("2 selected · 3.0 MB")).toBeTruthy();

    const campaign = screen.getByTitle("Campaign Brief Q1.pdf").closest<HTMLElement>('[role="row"]');
    if (!campaign) {
      throw new Error("Campaign Brief row missing");
    }
    fireEvent.click(campaign);
    expect(screen.getByText("1 selected · 1.1 MB")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Activity" }));
    expect(screen.queryByText("1 selected · 1.1 MB")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /Approve Scribe/ }));
    expect(screen.getByRole("button", { name: "2 awaiting approval" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Reject Ledger/ }));
    expect(screen.getByRole("button", { name: "1 awaiting approval" })).toBeTruthy();

    fireEvent.click(within(screen.getByRole("status")).getByRole("button", { name: /Undo/ }));
    expect(screen.getByRole("button", { name: "2 awaiting approval" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Explorer" }));
    expect(screen.getByText("2 selected · 3.0 MB")).toBeTruthy();
  });
});
