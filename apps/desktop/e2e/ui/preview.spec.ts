import { expect, test } from "@playwright/test";

/**
 * Preview in the details panel against the fixture transport (S4-08, D-139).
 *
 * Text is shown as text, including HTML and SVG source. Images are only requested through a
 * `data:` URL in `<img>`.
 */
test.describe("details preview", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
  });

  test("shows a text preview after the selection settled", async ({ page }) => {
    await page.getByTitle("color-tokens.json").click();
    const details = page.getByRole("complementary", { name: "Details" });

    const preview = details.locator('[data-preview="text"]');
    await expect(preview).toBeVisible();
    await expect(preview).toContainText('"brand-primary"');
  });

  test("shows HTML source as text, not as markup", async ({ page }) => {
    await page.getByRole("main").getByRole("button", { name: /^Web/ }).dblclick();
    await page.getByTitle("index.html").click();

    const details = page.getByRole("complementary", { name: "Details" });
    const preview = details.locator('[data-preview="text"]');
    await expect(preview).toBeVisible();
    await expect(preview).toContainText("<!doctype html>");
    await expect(details.locator("iframe")).toHaveCount(0);
  });

  test("shows a PNG image through a data URL in img", async ({ page }) => {
    await page.getByRole("main").getByRole("button", { name: /^Logos/ }).dblclick();
    await page.getByRole("main").getByRole("button", { name: /^Exports/ }).dblclick();
    await page.getByTitle("logo-1024.png").click();

    const details = page.getByRole("complementary", { name: "Details" });
    const image = details.locator('[data-preview="image"] img');
    await expect(image).toBeVisible();
    await expect(image).toHaveAttribute("src", /^data:image\/png;base64,/);
  });

  test("explains that a PDF has no preview", async ({ page }) => {
    await page.getByRole("main").getByRole("button", { name: /^Print/ }).dblclick();
    await page.getByTitle("poster.pdf").click();

    const details = page.getByRole("complementary", { name: "Details" });
    await expect(details).toContainText("No preview for this file type.");
  });
});
