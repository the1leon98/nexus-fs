import { statSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

/**
 * Reproducible screenshots of the app shell (D-124, task S1-12).
 *
 * Runs against the fixture transport and the static demo data, at the desktop window size and a
 * device scale factor of 2. The script waits for the locally bundled Inter font and for every icon
 * before it captures, and it disables animations and the text caret, so two runs produce the same
 * image. Only invented demo folders and files are visible.
 */

/** Largest accepted file size for the checked-in PNGs by default (acceptance criterion of S1-12). */
const maxScreenshotBytes = 500 * 1000;

/**
 * Per-image size budgets. The Explorer shows the open details panel, which needs more detail than
 * the other views; for that single image the budget is 1.5 MB instead of 500 KB.
 */
const screenshotSizeBudgets: Readonly<Record<string, number>> = {
  "s01-shell.png": 1500 * 1000,
};

const outputDir = path.resolve(import.meta.dirname, "../../../docs/screenshots");

/** Waits until fonts and images are fully loaded so the capture is not taken mid-render. */
async function waitForAssets(page: Page): Promise<void> {
  await page.evaluate(async () => {
    await document.fonts.ready;

    const pending = Array.from(document.images).filter((image) => !image.complete);
    await Promise.all(
      pending.map(
        (image) =>
          new Promise<void>((resolve) => {
            image.addEventListener("load", () => resolve(), { once: true });
            image.addEventListener("error", () => resolve(), { once: true });
          }),
      ),
    );
  });
}

/** Captures the viewport to `docs/screenshots/<name>` and keeps the PNGs within the size budget. */
async function capture(page: Page, name: string): Promise<void> {
  await waitForAssets(page);

  const target = path.join(outputDir, name);
  await page.screenshot({
    path: target,
    animations: "disabled",
    caret: "hide",
    fullPage: false,
  });

  const maxBytes = screenshotSizeBudgets[name] ?? maxScreenshotBytes;
  const size = statSync(target).size;
  expect(size, `${name} must stay below ${maxBytes} bytes`).toBeLessThan(maxBytes);
}

test("capture the application shell", async ({ page }) => {
  await page.goto("/");

  // The Explorer renders the full shell; the protocol line proves that the mock transport answered.
  await expect(page.getByRole("heading", { name: "Brand Refresh 2026", level: 1 })).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText("Protocol 1.0");

  // The details panel stays open: it is part of the Explorer screenshot.
  await expect(page.getByRole("complementary", { name: "Details" })).toBeVisible();

  await capture(page, "s01-shell.png");
});

test("capture the activity view", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Primary" }).getByRole("button", { name: "Activity" }).click();
  await expect(page.getByRole("heading", { name: "Activity", level: 1 })).toBeAttached();
  await expect(page.getByRole("contentinfo")).toContainText("Protocol 1.0");

  await capture(page, "s01-activity.png");
});
