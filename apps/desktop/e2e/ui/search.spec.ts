import { expect, test } from "@playwright/test";

/**
 * Search page against the fixture transport (S4-06).
 *
 * The fixture search reads the same invented folder listing as the Explorer and the content
 * fixtures in `e2e/fixtures/file-contents.json`.
 */
test.describe("search", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
  });

  test("opens with Ctrl+K, finds by name and content, filters and opens a result", async ({
    page,
  }) => {
    // The shortcut is installed on mount; wait until the shell is there instead of racing it.
    await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
    await page.keyboard.press("Control+k");

    const field = page.getByRole("searchbox", { name: "Search query" });
    await expect(field).toBeFocused();
    await field.fill("brand");

    await expect(page.getByText("4 results across 1 storage area", { exact: false })).toBeVisible();
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toBeVisible();
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toBeVisible();

    // The first hit matched both ways, so it carries both badges.
    const brandRow = page.getByTitle("Brand Guidelines v4.docx");
    await expect(brandRow.getByText("Name", { exact: true })).toBeVisible();
    await expect(brandRow.getByText("Content", { exact: true })).toBeVisible();
    // A content hit shows one context line from `files.read`.
    await expect(page.locator('[data-snippet="Brand Guidelines v4.docx"]')).toContainText(
      "Brand colours are listed in the appendix",
    );

    // Type filter: only PDF stays, the DOCX hit disappears.
    const pdfFilter = page.getByText("PDF", { exact: true });
    await pdfFilter.click();
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toBeVisible();
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toHaveCount(0);
    await pdfFilter.click();

    // Mode "Name" finds only the name hit; "Content" does not know the file name.
    await page.getByRole("searchbox", { name: "Search query" }).fill("guidelines");
    await page.getByRole("button", { name: "Name", exact: true }).click();
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toBeVisible();
    await page.getByRole("button", { name: "Content", exact: true }).click();
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toHaveCount(0);
    await expect(page.getByText("No results for “guidelines”.", { exact: false })).toBeVisible();

    // Open a content hit: the Explorer opens the folder and selects the file.
    await page.getByRole("searchbox", { name: "Search query" }).fill("brand");
    await page.getByRole("button", { name: "Name + content" }).click();
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toBeVisible();
    await page.getByTitle("Brand Guidelines v4.docx").click();
    await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
    const row = page.getByTitle("Brand Guidelines v4.docx").locator('xpath=ancestor::*[@role="row"]');
    await expect(row).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("complementary", { name: "Details" })).toContainText(
      "D:\\NEXUS Demo\\Projects\\Brand Guidelines v4.docx",
    );
  });

  test("opens the search page from the toolbar field", async ({ page }) => {
    const toolbarSearch = page.getByRole("searchbox", { name: "Search files and content" });
    await toolbarSearch.fill("appe");
    await toolbarSearch.press("Enter");

    await expect(page.getByRole("searchbox", { name: "Search query" })).toHaveValue("appe");
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toBeVisible();
  });
});
