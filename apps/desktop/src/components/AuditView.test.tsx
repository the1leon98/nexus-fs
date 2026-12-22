// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AuditView } from "./AuditView";

const { nexusCall, pickFolder } = vi.hoisted(() => ({
  nexusCall: vi.fn(),
  pickFolder: vi.fn(),
}));
vi.mock("../lib/nexus", () => ({ nexusCall }));
vi.mock("../lib/pickFolder", () => ({ pickFolder }));

describe("AuditView", () => {
  beforeEach(() => {
    nexusCall.mockReset();
    pickFolder.mockReset();
    pickFolder.mockResolvedValue("D:\\Exports");
  });

  it("renders audit targets and details as text, including hostile markup", async () => {
    const hostile = "<script>alert('x')</script> **bold**";
    nexusCall.mockResolvedValue({
      events: [
        {
          event_id: 1,
          ts: Date.now(),
          principal: "agent:scribe",
          event_type: "permission_denied",
          target: hostile,
          details: { method: "files.read", permission: "filesystem.read" },
        },
      ],
      next_cursor: null,
    });

    const { container } = render(<AuditView profiles={[]} />);
    expect(await screen.findByText(hostile)).toBeTruthy();
    const row = container.querySelector('[data-audit-id="1"]');
    expect(row?.textContent).toContain("Permission denied");
    expect(row?.textContent).toContain("files.read");
    expect(container.querySelector("script")).toBeNull();
    expect(container.querySelector("strong")).toBeNull();
    expect(container.innerHTML).not.toContain("<script>alert");
    await waitFor(() =>
      expect(nexusCall).toHaveBeenCalledWith({
        method: "audit.list",
        params: {},
      }),
    );
  });

  it("labels a CLI caller as You (CLI) without exposing the internal principal", async () => {
    nexusCall.mockResolvedValue({
      events: [
        {
          event_id: 7,
          ts: Date.now(),
          principal: "user:cli",
          event_type: "operation_executed",
          target: "files.move",
          details: {},
        },
      ],
      next_cursor: null,
    });

    const { container } = render(<AuditView profiles={[]} />);
    const row = await screen.findByText("You (CLI)");
    expect(row).toBeTruthy();
    expect(container.textContent).not.toContain("user:cli");
  });

  it("passes the filters to audit.list", async () => {
    nexusCall.mockResolvedValue({ events: [], next_cursor: null });
    render(<AuditView profiles={[]} />);
    await waitFor(() => expect(nexusCall).toHaveBeenCalled());
    nexusCall.mockClear();

    fireEvent.change(screen.getByLabelText("Event type"), {
      target: { value: "tool_call" },
    });
    fireEvent.change(screen.getByLabelText("Filter by caller"), {
      target: { value: "user:desktop" },
    });
    await waitFor(() =>
      expect(nexusCall).toHaveBeenCalledWith({
        method: "audit.list",
        params: { principal: "user:desktop", event_type: "tool_call" },
      }),
    );
  });

  it("lists the export file in a dialog and saves only after confirmation", async () => {
    nexusCall.mockImplementation(async (request: { method: string; params: Record<string, unknown> }) => {
      if (request.method === "audit.list") {
        return { events: [], next_cursor: null };
      }
      if (request.method === "audit.export") {
        return {
          directory: request.params["target_dir"],
          file_name: "nexus-audit.jsonl",
          event_count: 2,
          written: request.params["dry_run"] !== true,
        };
      }
      throw new Error(`Unexpected call ${request.method}`);
    });
    render(<AuditView profiles={[]} />);
    await waitFor(() => expect(nexusCall).toHaveBeenCalled());
    fireEvent.change(screen.getByLabelText("Event type"), {
      target: { value: "tool_call" },
    });
    await screen.findByText("No audit events match these filters.");
    nexusCall.mockClear();

    const exportButton = screen.getByRole("button", { name: "Export JSONL" });
    await waitFor(() =>
      expect((exportButton as HTMLButtonElement).disabled).toBe(false),
    );
    fireEvent.click(exportButton);
    const dialog = await screen.findByRole("dialog", {
      name: "Save audit export",
    });
    expect(within(dialog).getByText("nexus-audit.jsonl")).toBeTruthy();
    expect(within(dialog).getByText(/2 matching audit events/)).toBeTruthy();
    expect(nexusCall).toHaveBeenCalledWith({
      method: "audit.export",
      params: {
        target_dir: "D:\\Exports",
        event_type: "tool_call",
        dry_run: true,
      },
    });

    fireEvent.click(within(dialog).getByRole("button", { name: "Save export" }));
    await waitFor(() =>
      expect(nexusCall).toHaveBeenCalledWith({
        method: "audit.export",
        params: {
          target_dir: "D:\\Exports",
          event_type: "tool_call",
          dry_run: false,
        },
      }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(
      await screen.findByText("Saved 2 audit events to D:\\Exports\\nexus-audit.jsonl."),
    ).toBeTruthy();
  });

  it("shows an error when the export target already exists", async () => {
    nexusCall.mockImplementation(async (request: { method: string }) => {
      if (request.method === "audit.list") {
        return { events: [], next_cursor: null };
      }
      throw new Error("nexus-audit.jsonl already exists in the target folder");
    });
    render(<AuditView profiles={[]} />);
    await waitFor(() => expect(nexusCall).toHaveBeenCalled());

    const exportButton = screen.getByRole("button", { name: "Export JSONL" });
    await waitFor(() =>
      expect((exportButton as HTMLButtonElement).disabled).toBe(false),
    );
    fireEvent.click(exportButton);
    expect((await screen.findByRole("alert")).textContent).toContain(
      "nexus-audit.jsonl already exists in the target folder",
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
