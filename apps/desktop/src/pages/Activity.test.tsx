// @vitest-environment jsdom
import { fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import { ActivityPage } from "./Activity";

beforeEach(() => {
  vi.stubEnv("VITE_NEXUS_MOCK", "1");
});

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("ActivityPage", () => {
  it("shows pending approval cards and the operation history", async () => {
    renderWithWorkspace(<ActivityPage />);

    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    expect(
      screen.getByRole("heading", { name: "Waiting for your approval" }),
    ).toBeTruthy();
    expect(await screen.findByLabelText("3 pending approvals")).toBeTruthy();
    expect(await screen.findAllByRole("article")).toHaveLength(3);
    expect(
      screen.getByText("Tightened the hero copy and fixed 3 spelling errors."),
    ).toBeTruthy();
    expect(screen.getAllByText(/claimed by the client/).length).toBeGreaterThan(0);
    expect(screen.getByRole("region", { name: "History" })).toBeTruthy();

    expect(
      await screen.findByText(
        "Rename Invoice_HS-2026-014.pdf to Invoice_HS-2026-015.pdf",
      ),
    ).toBeTruthy();
    expect(
      screen.getByText(
        "NEXUS could not tell whether this step ran. Please check the file yourself.",
      ),
    ).toBeTruthy();
    expect(
      screen.getByText("Restore deleted files in the Windows recycle bin."),
    ).toBeTruthy(); // People read "You", not the internal principal name (UI_SPEC Activity).
    expect(screen.queryByText(/user:desktop/)).toBeNull();
    expect(screen.getByText("Done · Rename · You")).toBeTruthy();
    // Operations made through the CLI keep their origin in Activity.
    expect(
      await screen.findByText("Move cli-report.txt to Archive"),
    ).toBeTruthy();
    expect(screen.getByText("Done · Move · You (CLI)")).toBeTruthy();
  });

  it("reports that this session has nothing to undo", async () => {
    renderWithWorkspace(<ActivityPage />);

    fireEvent.click(screen.getByRole("button", { name: /Undo last/ }));
    expect(screen.getByRole("status").textContent).toContain(
      "Nothing to undo from this session.",
    );
  });
});
