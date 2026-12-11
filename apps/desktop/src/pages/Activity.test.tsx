// @vitest-environment jsdom
import { fireEvent, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import { ActivityPage } from "./Activity";

describe("ActivityPage", () => {
  it("stays honestly empty until approvals and history exist", () => {
    renderWithWorkspace(<ActivityPage />);

    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Waiting for your approval" })).toBeTruthy();
    expect(screen.queryAllByRole("article")).toHaveLength(0);
    expect(screen.getByLabelText("0 pending approvals")).toBeTruthy();
    expect(screen.getByText(/Nothing waiting for your approval/)).toBeTruthy();
    expect(screen.getByRole("region", { name: "History" })).toBeTruthy();
    expect(screen.getByText("No history entries for this filter.")).toBeTruthy();
  });

  it("reports unavailable undo instead of faking a success", () => {
    renderWithWorkspace(<ActivityPage />);

    fireEvent.click(screen.getByRole("button", { name: /Undo last/ }));
    expect(screen.getByRole("status").textContent).toContain("Available in a later version");
  });
});
