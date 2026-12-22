import { expect, test } from "@playwright/test";

/**
 * Smoke tests for the application shell against the mock transport (D-116).
 *
 * The shell renders the same components as in the desktop window; only the Tauri commands are
 * replaced by fixtures, so navigation, storage areas and the folder view are exercised end to end
 * in a browser.
 */
test.describe("application shell", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
  });

  test("loads with the mocked core status and the fixture storage area", async ({ page }) => {
    await expect(page.getByText("NEXUS FS", { exact: true })).toBeVisible();
    const appIcon = page.locator("header img").first();
    await expect(appIcon).toBeVisible();
    expect(await appIcon.evaluate((icon: HTMLImageElement) => icon.naturalWidth)).toBeGreaterThan(0);
    await expect(page.getByRole("navigation", { name: "Primary" })).toBeVisible();
    await expect(page.getByRole("complementary", { name: "Sidebar" })).toContainText(
      "Projects (D:)",
    );

    const statusBar = page.getByRole("contentinfo");
    await expect(statusBar).toContainText("4 folders · 5 files here");
    await expect(statusBar).toContainText("Not indexed yet");
    await expect(statusBar).toContainText("Protocol 1.0");
  });

  test("navigates to all six areas", async ({ page }) => {
    const rail = page.getByRole("navigation", { name: "Primary" });

    for (const [area, heading] of [
      ["Home", "Home"],
      ["Explorer", "Projects (D:)"],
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

  test("labels folder cards with the file types of each subfolder", async ({ page }) => {
    await page.goto("/");
    const main = page.getByRole("main");

    const logos = main.getByRole("button", { name: /^Logos/ });
    const photography = main.getByRole("button", { name: /^Photography/ });
    await expect(logos.getByText("SVG", { exact: true })).toBeVisible();
    await expect(photography.getByText("JPG", { exact: true })).toBeVisible();
    await expect(photography.getByText("SVG", { exact: true })).toHaveCount(0);
  });

  test("adds a storage area through the host folder dialog", async ({ page }) => {
    const sidebar = page.getByRole("complementary", { name: "Sidebar" });
    await sidebar.getByRole("button", { name: "Add storage area" }).click();
    await page.getByRole("button", { name: "Choose another folder…" }).click();

    await expect(sidebar).toContainText("New Storage");
  });

  test("adds the ticked Windows folders and leaves the drives alone", async ({ page }) => {
    await page.goto("/?mock-no-roots");
    const sidebar = page.getByRole("complementary", { name: "Sidebar" });
    await page.getByRole("main").getByRole("button", { name: "Add Windows folders" }).click();

    const dialog = page.getByRole("dialog", { name: "Add storage areas" });
    await expect(dialog.getByRole("checkbox", { name: "Desktop" })).toBeChecked();
    await expect(dialog.getByRole("checkbox", { name: "Backup (E:)" })).not.toBeChecked();
    await expect(dialog).not.toContainText("(C:)");
    await dialog.getByText("Downloads", { exact: true }).click();
    await dialog.getByRole("button", { name: "Add 2 folders" }).click();

    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Desktop", level: 1 })).toBeVisible();
    await expect(sidebar.getByRole("region", { name: "Storage" })).toContainText("Documents");
    await expect(sidebar.getByRole("region", { name: "Storage" })).not.toContainText("Downloads");

    await sidebar.getByRole("button", { name: "Add storage area" }).click();
    await expect(dialog.getByRole("checkbox", { name: "Desktop" })).toBeDisabled();
    await expect(dialog.getByText("Already in NEXUS")).toHaveCount(2);
  });

  test("removes a storage area only after a confirmation", async ({ page }) => {
    const storage = page
      .getByRole("complementary", { name: "Sidebar" })
      .getByRole("region", { name: "Storage" });
    const remove = storage.getByRole("button", { name: "Remove Projects (D:) from NEXUS" });
    const dialog = page.getByRole("dialog", { name: "Remove storage area" });

    await storage.getByText("Projects (D:)").hover();
    await remove.click();
    await expect(dialog).toContainText("Your files stay in");
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(storage).toContainText("Projects (D:)");

    await storage.getByText("Projects (D:)").click({ button: "right" });
    await dialog.getByRole("button", { name: "Remove from NEXUS" }).click();
    await expect(storage).not.toContainText("Projects (D:)");
    await expect(page.getByRole("main")).toContainText("Add a folder to get started.");
  });

  test("creates a managed NEXUS folder from the empty state", async ({ page }) => {
    await page.goto("/?mock-no-roots");

    const main = page.getByRole("main");
    await expect(main).toContainText("Add a folder to get started.");
    await page
      .getByRole("complementary", { name: "Sidebar" })
      .getByRole("button", { name: "Create NEXUS folder" })
      .click();

    await expect(page.getByRole("heading", { name: "NEXUS", level: 1 })).toBeVisible();
    await expect(page.getByRole("complementary", { name: "Sidebar" })).toContainText("NEXUS");
  });

  test("opens folders three levels deep, shows metadata and walks the folder history", async ({
    page,
  }) => {
    const main = page.getByRole("main");
    await main.getByRole("button", { name: /^Logos/ }).dblclick();
    await expect(page.getByRole("heading", { name: "Logos", level: 1 })).toBeVisible();
    await expect(main).toContainText("Logo_Mark_Black.svg");

    await main.getByRole("button", { name: /^Exports/ }).dblclick();
    await expect(page.getByRole("heading", { name: "Exports", level: 1 })).toBeVisible();
    await expect(main).toContainText("logo-1024.png");

    await page.getByRole("button", { name: "Back" }).click();
    await expect(page.getByRole("heading", { name: "Logos", level: 1 })).toBeVisible();
    await page.getByRole("button", { name: "Back" }).click();
    await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();

    await page.getByTitle("Brand Guidelines v4.docx").click();
    const details = page.getByRole("complementary", { name: "Details" });
    await expect(details).toContainText("Brand Guidelines v4.docx");
    await expect(details).toContainText("D:\\NEXUS Demo\\Projects\\Brand Guidelines v4.docx");
  });

  test("shows index progress and updates the folder and sidebar from live events", async ({
    page,
  }) => {
    // The timed event script only runs when the page asks for it (S3-08 mock transport).
    await page.goto("/?mock-events=1&mock-offline=1");

    const statusBar = page.getByRole("contentinfo");
    await expect(statusBar).toContainText("Indexing…");
    await expect(statusBar).toContainText(/Indexed · \d{2}:\d{2}/, { timeout: 10_000 });

    // `index.changed` for the open root adds a file to the fixture and reloads the folder.
    await expect(page.getByRole("main")).toContainText("Live update.txt", { timeout: 10_000 });

    // `root.status_changed` updates the sidebar without a restart.
    await expect(page.getByRole("complementary", { name: "Sidebar" })).toContainText("Offline", {
      timeout: 10_000,
    });
  });
});

test("only the content areas scroll in a low window, never the whole page", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 600 });
  const overflow = () =>
    page.evaluate(
      () => document.documentElement.scrollHeight - document.documentElement.clientHeight,
    );

  await page.goto("/");
  await expect(page.getByRole("checkbox", { name: /^Select / }).first()).toBeAttached();
  expect(await overflow()).toBe(0);

  await page.getByRole("button", { name: "Grid" }).click();
  expect(await overflow()).toBe(0);

  await page.keyboard.press("Control+k");
  await expect(page.getByRole("radio").first()).toBeAttached();
  expect(await overflow()).toBe(0);
});
