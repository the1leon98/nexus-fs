import { expect, test } from "@playwright/test";

/**
 * Smoke tests for the application shell against the mock transport (D-116).
 *
 * The shell renders the same components as in the desktop window; only the Tauri command is
 * replaced by fixtures, so navigation and the status line are exercised end to end in a browser.
 */
test.describe("application shell", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
  });

  test("loads with the mocked core status", async ({ page }) => {
    await expect(page.getByText("NEXUS FS", { exact: true })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Primary" })).toBeVisible();

    const statusBar = page.getByRole("contentinfo");
    await expect(statusBar).toContainText("4 folders · 14 files here · 40 in total");
    await expect(statusBar).toContainText("Protocol 1.0");
  });

  test("navigates to all six areas", async ({ page }) => {
    const rail = page.getByRole("navigation", { name: "Primary" });

    for (const [area, heading] of [
      ["Home", "Home"],
      ["Explorer", "Brand Refresh 2026"],
      ["Search", "Search"],
      ["AI Workspace", "AI Workspace"],
      ["Activity", "Activity"],
      ["Settings", "Settings"],
    ] as const) {
      const button = rail.getByRole("button", { name: area });
      await button.click();
      await expect(button).toHaveAttribute("aria-current", "page");
      await expect(page.getByRole("heading", { name: heading, level: 1 })).toBeAttached();
    }
  });

  test("keeps the approval counter in sync with the demo state", async ({ page }) => {
    const statusBar = page.getByRole("contentinfo");
    await expect(statusBar).toContainText("3 awaiting approval");

    await page.getByRole("navigation", { name: "Primary" }).getByRole("button", { name: "Activity" }).click();
    await page.getByRole("button", { name: /Approve Scribe/ }).click();

    await expect(statusBar).toContainText("2 awaiting approval");
  });
});
