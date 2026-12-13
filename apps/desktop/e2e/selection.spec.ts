import { expect, test } from "@playwright/test";

/**
 * Selection behaviour of the Explorer against the fixture transport (S6-00).
 *
 * A right click selects the row or card it belongs to (like Explorer), a double click on a folder
 * card opens it without marking page text, and a toast can always be dismissed by hand.
 */

test("a right click on a row selects it", async ({ page }) => {
  await page.goto("/");
  await page.getByTitle("Campaign Brief Q1.pdf").click();
  await page.getByTitle("Brand Guidelines v4.docx").click({ button: "right" });

  await expect(
    page.locator('[data-file-id="Brand Guidelines v4.docx"]'),
  ).toHaveAttribute("aria-selected", "true");
  await expect(
    page.locator('[data-file-id="Campaign Brief Q1.pdf"]'),
  ).toHaveAttribute("aria-selected", "false");
  await expect(page.getByRole("menu", { name: "File actions" })).toBeVisible();
});

test("a right click inside the selection keeps it", async ({ page }) => {
  await page.goto("/");
  await page.getByTitle("Campaign Brief Q1.pdf").click();
  await page.getByTitle("Brand Guidelines v4.docx").click({ modifiers: ["Control"] });
  await expect(page.getByRole("contentinfo")).toContainText("2 selected");

  await page.getByTitle("Brand Guidelines v4.docx").click({ button: "right" });
  await expect(page.getByRole("contentinfo")).toContainText("2 selected");
});

test("a double click on a folder card opens it without marking page text", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByRole("main").getByRole("button", { name: /^Photography/ }).dblclick();

  await expect(page.getByRole("heading", { name: "Photography", level: 1 })).toBeVisible();
  const selected = await page.evaluate(() => window.getSelection()?.toString() ?? "");
  expect(selected).toBe("");
});

test("a toast can be closed", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "New folder" }).click();
  await page.getByLabel("Folder name").fill("Moodboard");
  await page.getByRole("button", { name: "Create folder" }).click();

  const toast = page.getByRole("status");
  await expect(toast).toContainText("Created folder");
  await page.getByRole("button", { name: "Close notification" }).click();
  await expect(toast).toBeHidden();
});
