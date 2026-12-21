// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { WorkspaceProvider } from "../app/workspace";
import { SettingsPage } from "./Settings";
import { nexusCall } from "../lib/nexus";

const { pickFolder } = vi.hoisted(() => ({ pickFolder: vi.fn() }));
vi.mock("../lib/pickFolder", () => ({ pickFolder }));

vi.mock("../lib/nexus", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/nexus")>();
  return { ...actual, nexusCall: vi.fn() };
});

vi.mock("../lib/events", () => ({
  listenNexusEvents: vi.fn(async () => () => {}),
}));

function renderSecurity() {
  return render(
    <WorkspaceProvider>
      <SettingsPage initialSection="security" />
    </WorkspaceProvider>,
  );
}

function installBaseMock() {
  vi.mocked(nexusCall).mockImplementation(async (request) => {
    switch (request.method) {
      case "roots.list":
        return { roots: [] } as never;
      case "profiles.list":
        return { profiles: [] } as never;
      case "grants.list":
        return { grants: [] } as never;
      case "settings.get":
        return {
          settings: [{ key: "user.display_name", value: "" }],
        } as never;
      default:
        throw new Error(`Unexpected call ${request.method}`);
    }
  });
}

beforeEach(() => {
  vi.mocked(nexusCall).mockReset();
  pickFolder.mockReset();
  pickFolder.mockResolvedValue("D:\\Exports");
  installBaseMock();
});

describe("SettingsPage problem report", () => {
  it("lists the report files and saves only after confirmation", async () => {
    vi.mocked(nexusCall).mockImplementation(async (request) => {
      switch (request.method) {
        case "diagnostics.report":
          return {
            directory: request.params.target_dir,
            folder_name: "nexus-report",
            files: [
              "nexus-report/report.json",
              "nexus-report/settings.json",
              "nexus-report/logs/nexusd.log.2026-12-21",
            ],
            version: "0.1.0",
            windows_build: "10.0.22631",
            written: request.params.dry_run !== true,
          } as never;
        case "roots.list":
          return { roots: [] } as never;
        case "profiles.list":
          return { profiles: [] } as never;
        case "grants.list":
          return { grants: [] } as never;
        case "settings.get":
          return {
            settings: [{ key: "user.display_name", value: "" }],
          } as never;
        default:
          throw new Error(`Unexpected call ${request.method}`);
      }
    });
    renderSecurity();
    await screen.findByRole("heading", { name: "Security & backup" });

    expect(screen.getByText(/%USERPROFILE%/)).toBeTruthy();
    expect(
      screen.getByText(/file and folder names may still appear/i),
    ).toBeTruthy();

    fireEvent.click(
      screen.getByRole("button", { name: "Create problem report" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "Save problem report",
    });
    const list = within(dialog).getByLabelText("Files to save");
    expect(list.textContent).toContain("nexus-report/report.json");
    expect(list.textContent).toContain("nexus-report/settings.json");
    expect(list.textContent).toContain(
      "nexus-report/logs/nexusd.log.2026-12-21",
    );
    expect(dialog.textContent).toContain("%USERPROFILE%");
    expect(nexusCall).toHaveBeenCalledWith({
      method: "diagnostics.report",
      params: { target_dir: "D:\\Exports", dry_run: true },
    });

    fireEvent.click(within(dialog).getByRole("button", { name: "Save report" }));
    await waitFor(() =>
      expect(nexusCall).toHaveBeenCalledWith({
        method: "diagnostics.report",
        params: { target_dir: "D:\\Exports", dry_run: false },
      }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(
      await screen.findByText(
        "Saved the problem report to D:\\Exports\\nexus-report.",
      ),
    ).toBeTruthy();
  });

  it("shows an error when the report folder already exists", async () => {
    vi.mocked(nexusCall).mockImplementation(async (request) => {
      if (request.method === "diagnostics.report") {
        throw new Error("nexus-report already exists in the target folder");
      }
      switch (request.method) {
        case "roots.list":
          return { roots: [] } as never;
        case "profiles.list":
          return { profiles: [] } as never;
        case "grants.list":
          return { grants: [] } as never;
        case "settings.get":
          return {
            settings: [{ key: "user.display_name", value: "" }],
          } as never;
        default:
          throw new Error(`Unexpected call ${request.method}`);
      }
    });
    renderSecurity();
    await screen.findByRole("heading", { name: "Security & backup" });

    fireEvent.click(
      screen.getByRole("button", { name: "Create problem report" }),
    );
    expect((await screen.findByRole("alert")).textContent).toContain(
      "nexus-report already exists in the target folder",
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
