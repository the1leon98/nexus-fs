// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

vi.mock("../lib/startup", () => ({
  readStartupError: () =>
    Promise.resolve("NEXUS FS could not open its data folder. Set NEXUS_DATA_DIR."),
}));

import { AppShell } from "./AppShell";

describe("AppShell startup error", () => {
  it("shows the message of the host instead of closing the window", async () => {
    render(<AppShell />);

    expect(
      await screen.findByRole("heading", { name: "NEXUS FS could not start" }),
    ).toBeTruthy();
    expect(
      screen.getByText("NEXUS FS could not open its data folder. Set NEXUS_DATA_DIR."),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Minimize" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Maximize or restore" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Close" })).toBeTruthy();
  });
});
