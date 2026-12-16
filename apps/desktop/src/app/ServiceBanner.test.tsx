// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ServiceBanner } from "./ServiceBanner";

describe("ServiceBanner", () => {
  it("shows that the NEXUS service is not reachable and offers Retry", () => {
    const onRetry = vi.fn();
    render(<ServiceBanner onRetry={onRetry} />);

    expect(screen.getByRole("alert").textContent).toContain("NEXUS service not reachable");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });
});
