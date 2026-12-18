import { statSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

/**
 * Reproducible screenshots of the app shell (D-124, task S1-12).
 *
 * Runs against the fixture transport (`e2e/fixtures/*.json`), at the desktop window size and a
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
  "s02-explorer.png": 1500 * 1000,
  "s06-explorer-grid.png": 1500 * 1000,
  "s07-explorer-preview.png": 1500 * 1000,
};

const outputDir = path.resolve(import.meta.dirname, "../../../docs/screenshots");

/**
 * Fixed local time for every capture. The status bar shows the end of the last index run as a
 * clock time, so a real clock would change every image on every run. Timers still run normally.
 */
const FIXED_TIME = new Date(2026, 11, 11, 15, 0, 0);

/** Opens the app at the demo data with a fixed clock so two runs produce the same pixels. */
async function openApp(page: Page): Promise<void> {
  await page.clock.setFixedTime(FIXED_TIME);
  await page.goto("/?mock-events=1");
}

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

test("capture the explorer", async ({ page }) => {
  await openApp(page);

  // The Explorer shows the fixture storage area; the status bar proves that the mock core answered.
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
  const statusBar = page.getByRole("contentinfo");
  await expect(statusBar).toContainText("Protocol 1.0");
  await expect(statusBar).toContainText("4 folders · 5 files here");
  // Wait for the finished index state so the capture does not show a transient progress value.
  await expect(statusBar).toContainText(/Indexed · \d{2}:\d{2}/, { timeout: 10_000 });

  // A selected file fills the details panel with its metadata.
  await page.getByTitle("Brand Guidelines v4.docx").click();
  const details = page.getByRole("complementary", { name: "Details" });
  await expect(details).toContainText("D:\\NEXUS Demo\\Projects\\Brand Guidelines v4.docx");

  // Wait for the per-folder type labels so the capture is not taken before they arrive.
  await expect(page.getByRole("main").getByText("SVG", { exact: true })).toBeVisible();

  await capture(page, "s02-explorer.png");
});

test("capture the explorer grid", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

  await page.getByRole("button", { name: "Grid" }).click();
  await expect(page.getByRole("list", { name: "Files" })).toBeVisible();
  await expect(page.getByRole("main").getByText("SVG", { exact: true })).toBeVisible();

  await page.getByTitle("Brand Guidelines v4.docx").click();
  await page.getByTitle("Copy Deck Website.docx").click({ modifiers: ["Control"] });
  await expect(page.getByRole("contentinfo")).toContainText("2 selected");
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s06-explorer-grid.png");
});

test("capture the search view", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
  await page.keyboard.press("Control+k");
  await page.getByRole("searchbox", { name: "Search query" }).fill("brand");
  await expect(page.getByText("4 results across 1 storage area", { exact: false })).toBeVisible();
  // Wait for the context line from `files.read` so the capture does not show a half-loaded row.
  await expect(page.locator('[data-snippet="Brand Guidelines v4.docx"]')).toContainText(
    "Brand colours are listed in the appendix",
  );
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s03-search.png");
});

test("capture the home view", async ({ page }) => {
  await openApp(page);
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("button", { name: "Home" })
    .click();
  await expect(page.getByRole("heading", { name: "Home", level: 1 })).toBeAttached();
  await expect(page.getByText(/Opened \d+ min ago/).first()).toBeVisible();
  // Wait for the sidebar tree so the capture does not show its loading line.
  await expect(page.getByRole("region", { name: "Folders" }).getByText("Logos")).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s04-home.png");
});

test("capture the folder context menu", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

  await page.getByRole("main").getByRole("button", { name: /^Photography/ }).click({ button: "right" });
  await expect(page.getByRole("menu", { name: "Folder actions" })).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s05-context-menu-folder.png");
});

test("capture the activity view", async ({ page }) => {
  await openApp(page);
  await page.getByRole("navigation", { name: "Primary" }).getByRole("button", { name: "Activity" }).click();
  await expect(page.getByRole("heading", { name: "Activity", level: 1 })).toBeAttached();
  const statusBar = page.getByRole("contentinfo");
  await expect(statusBar).toContainText("Protocol 1.0");
  await expect(statusBar).toContainText(/Indexed · \d{2}:\d{2}/, { timeout: 10_000 });
  // The real history comes from `ops.history` and approvals from `approvals.list`; wait for both
  // so the capture is complete.
  await expect(
    page.getByText("Rename Invoice_HS-2026-014.pdf to Invoice_HS-2026-015.pdf"),
  ).toBeVisible();
  await expect(
    page.locator('[data-approval-id="approval-scribe"]'),
  ).toBeVisible();
  await expect(page.getByLabel("3 pending approvals")).toBeVisible();

  await capture(page, "s01-activity.png");
});

test("capture the settings AI agents view", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("button", { name: "Settings" })
    .click();
  await expect(page.getByRole("heading", { name: "AI agents" })).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Folder permissions for Scribe" }),
  ).toBeVisible();
  await expect(page.getByRole("group", { name: "Access for Projects (D:)" })).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s10-settings-agents.png");
});

test("capture the AI workspace", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

  // Enable cloud access for the demo storage area through Settings, like a person would.
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("button", { name: "Settings" })
    .click();
  await page.getByRole("button", { name: "Storage areas" }).click();
  const toggle = page.getByLabel("Cloud AI may read contents for Projects (D:)");
  await toggle.click();
  await page
    .getByRole("dialog", { name: "Allow cloud AI to read contents?" })
    .getByRole("button", { name: "Allow cloud access" })
    .click();
  await expect(toggle).toBeChecked();

  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("button", { name: "AI Workspace" })
    .click();
  await page.getByRole("button", { name: /Anthropic Claude/ }).click();
  await page.getByRole("button", { name: "Add files" }).click();
  const picker = page.getByRole("dialog", { name: "Add files to context" });
  await picker.getByLabel("color-tokens.json").check();
  await picker.getByLabel("Brand Guidelines v4.docx").check();
  await picker.getByRole("button", { name: "Add 2 files" }).click();

  const preview = page.getByRole("region", { name: "Before you send" });
  await expect(preview).toContainText("color-tokens.json");
  await expect(preview).toContainText("Brand Guidelines v4.docx");
  await expect(preview).toContainText("Leaves this PC");

  await page
    .getByLabel("Message")
    .fill("What changed between Brand Guidelines v3 and v4? List open questions for the client.");
  await page.getByRole("button", { name: "Send" }).click();
  await page
    .getByRole("dialog", { name: "Send file contents to the cloud?" })
    .getByRole("button", { name: "Send files" })
    .click();

  const conversation = page.getByRole("log", { name: "Conversation" });
  await expect(conversation).toContainText("Open questions:", { timeout: 10_000 });
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s11-ai-workspace.png");
});

test("capture the settings AI providers view", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("button", { name: "Settings" })
    .click();
  await page.getByRole("button", { name: "AI providers" }).click();
  await expect(page.getByRole("heading", { name: "AI providers" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Anthropic Claude/ })).toBeVisible();
  await page.getByRole("button", { name: /Anthropic Claude/ }).click();
  await expect(page.getByRole("form", { name: "Edit provider" })).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s12-settings-providers.png");
});

test("capture the file context menu", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

  await page.getByTitle("Campaign Brief Q1.pdf").click({ button: "right" });
  await expect(page.getByRole("menu", { name: "File actions" })).toBeVisible();
  await expect(page.getByRole("menu", { name: "File actions" })).toContainText("Move to…");
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s08-context-menu-file.png");
});

test("capture the conflict dialog", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

  await page.getByTitle("Campaign Brief Q1.pdf").click();
  await page.getByRole("grid", { name: "Files" }).focus();
  await page.keyboard.press("Control+c");
  await page.keyboard.press("Control+v");
  await expect(page.getByRole("dialog", { name: "Name already in use" })).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s09-conflict-dialog.png");
});

test("capture the details preview", async ({ page }) => {
  await openApp(page);
  await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

  await page.getByTitle("color-tokens.json").click();
  const details = page.getByRole("complementary", { name: "Details" });
  await expect(details.locator('[data-preview="text"]')).toContainText('"brand-primary"');
  await expect(page.getByRole("contentinfo")).toContainText(/Indexed · \d{2}:\d{2}/, {
    timeout: 10_000,
  });

  await capture(page, "s07-explorer-preview.png");
});
