import { expect, test } from "@playwright/test";

/**
 * Keyboard and multi-selection in the Explorer (S4-09, UI_SPEC.md 5).
 *
 * The keys that belong to Sprint 5 (F2, Del, Ctrl+C, Ctrl+Shift+M, Ctrl+Z) must stay without
 * effect: no dialog, no toast and no changed selection.
 */
test.describe("explorer keyboard", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
    await expect(
      page.getByRole("heading", { name: "Projects (D:)", level: 1 }),
    ).toBeVisible();
  });

  test("moves and selects rows with the arrow keys and clears with Escape", async ({
    page,
  }) => {
    const grid = page.getByRole("grid", { name: "Files" });
    await grid.focus();

    await page.keyboard.press("ArrowDown");
    await expect(
      page.getByRole("complementary", { name: "Details" }),
    ).toContainText("Brand Guidelines v4.docx");

    await page.keyboard.press("ArrowDown");
    await expect(
      page.getByRole("complementary", { name: "Details" }),
    ).toContainText("Copy Deck Website.docx");

    await page.keyboard.press("Shift+ArrowDown");
    await expect(
      page.getByRole("complementary", { name: "Details" }),
    ).toContainText("2 files selected");

    await page.keyboard.press("Escape");
    await expect(
      page.getByRole("complementary", { name: "Details" }),
    ).toContainText("Select a file to see its details.");
  });

  test("selects everything including folder cards with Ctrl+A", async ({ page }) => {
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Control+a");

    // 4 folder cards and 5 files (S6-07 step 6: folders count like in Windows Explorer).
    await expect(page.getByRole("contentinfo")).toContainText("9 selected");
    await expect(
      page.getByRole("complementary", { name: "Details" }),
    ).toContainText("9 items selected");
    await expect(
      page.locator('[data-folder-id][aria-selected="true"]'),
    ).toHaveCount(4);
  });

  test("opens a folder from the tree with Enter and walks it with the arrow keys", async ({
    page,
  }) => {
    const logRow = page.locator("[data-tree-row]").filter({ hasText: "Logos" });
    await logRow.focus();
    await page.keyboard.press("Enter");
    await expect(
      page.getByRole("heading", { name: "Logos", level: 1 }),
    ).toBeVisible();

    // The open path is expanded; Left collapses it, Right opens it again, Down enters it.
    await page.locator("[data-tree-row]").filter({ hasText: "Logos" }).focus();
    await page.keyboard.press("ArrowLeft");
    await expect(
      page.getByRole("button", { name: "Expand Logos" }),
    ).toBeVisible();
    await page.keyboard.press("ArrowRight");
    await expect(
      page.getByRole("button", { name: "Collapse Logos" }),
    ).toBeVisible();

    const exportsRow = page
      .locator("[data-tree-row]")
      .filter({ hasText: "Exports" });
    await expect(exportsRow).toBeVisible();
    await page.keyboard.press("ArrowDown");
    expect(
      await page.evaluate(() =>
        document.activeElement?.getAttribute("data-tree-row"),
      ),
    ).toBe("Logos\\Exports");
  });

  test("navigates the grid with the arrow keys", async ({ page }) => {
    await page.getByRole("button", { name: "Grid" }).click();
    const grid = page.getByRole("list", { name: "Files" });
    await grid.focus();
    const selected = page.locator('[data-file-id][aria-selected="true"]');
    const firstId = await grid
      .locator("[data-file-id]")
      .first()
      .getAttribute("data-file-id");

    // Without a selection the first arrow press selects the first file.
    await page.keyboard.press("ArrowRight");
    await expect(selected).toHaveAttribute("data-file-id", firstId ?? "");
    await page.keyboard.press("ArrowRight");
    await expect(selected).toHaveAttribute(
      "data-file-id",
      "Copy Deck Website.docx",
    );
  });

  test("keeps the selection when the view changes", async ({ page }) => {
    await page.getByTitle("Campaign Brief Q1.pdf").click();
    await page.getByRole("button", { name: "Grid" }).click();
    await expect(
      page.locator('[data-file-id="Campaign Brief Q1.pdf"]'),
    ).toHaveAttribute("aria-selected", "true");

    await page.getByRole("button", { name: "List" }).click();
    const row = page
      .getByTitle("Campaign Brief Q1.pdf")
      .locator('xpath=ancestor::*[@role="row"]');
    await expect(row).toHaveAttribute("aria-selected", "true");
  });

  test("goes back and forward with Alt+Left and Alt+Right and toggles the sidebar", async ({
    page,
  }) => {
    await page.getByRole("main").getByRole("button", { name: /^Logos/ }).dblclick();
    await expect(
      page.getByRole("heading", { name: "Logos", level: 1 }),
    ).toBeVisible();

    await page.keyboard.press("Alt+ArrowLeft");
    await expect(
      page.getByRole("heading", { name: "Projects (D:)", level: 1 }),
    ).toBeVisible();
    await page.keyboard.press("Alt+ArrowRight");
    await expect(
      page.getByRole("heading", { name: "Logos", level: 1 }),
    ).toBeVisible();

    const sidebar = page.getByRole("complementary", { name: "Sidebar" });
    await expect(sidebar).toBeVisible();
    await page.keyboard.press("Control+b");
    await expect(sidebar).toHaveCount(0);
    await page.keyboard.press("Control+b");
    await expect(
      page.getByRole("complementary", { name: "Sidebar" }),
    ).toBeVisible();
  });

  test("ignores the file shortcuts while the search field has the focus", async ({
    page,
  }) => {
    await page.keyboard.press("Control+k");
    const search = page.getByRole("searchbox", { name: "Search query" });
    await search.fill("campaign");

    // Delete, F2, Ctrl+C/V, Ctrl+Shift+M and Ctrl+Z belong to the text field, not to a file.
    for (const key of [
      "F2",
      "Delete",
      "Control+c",
      "Control+v",
      "Control+Shift+M",
      "Control+z",
    ]) {
      await page.keyboard.press(key);
    }

    await expect(search).toHaveValue("campaign");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("status")).toHaveCount(0);
  });
});
