import { expect, test } from "@playwright/test";

/**
 * Sidebar, Home, folder colours and tags against the fixture transport (S4-07).
 *
 * Pins, folder colours and tags are stored by the mock transport for the rest of the browser
 * session, exactly like the NEXUS database behind `ui.*` and `tags.*`.
 */
test.describe("library data", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Projects (D:)", level: 1 })).toBeVisible();
  });

  test("pins a folder: it appears on Home and in Favorites", async ({ page }) => {
    await page.getByRole("main").getByRole("button", { name: /^Logos/ }).dblclick();
    await expect(page.getByRole("heading", { name: "Logos", level: 1 })).toBeVisible();

    const exports = page.getByRole("main").getByRole("button", { name: /^Exports/ });
    await exports.click({ button: "right" });
    await page.getByRole("menuitem", { name: "Pin to Home" }).click();
    await expect(page.getByRole("status")).toContainText("Pinned to Home and Favorites");

    await page.getByRole("navigation", { name: "Primary" }).getByRole("button", { name: "Home" }).click();
    const main = page.getByRole("main");
    await expect(main.getByRole("button", { name: /^Exports/ })).toBeVisible();

    const sidebar = page.getByRole("complementary", { name: "Sidebar" });
    await expect(sidebar.getByRole("region", { name: "Favorites" })).toContainText("Exports");
  });

  test("changes a folder colour and keeps it on the card", async ({ page }) => {
    const web = page.getByRole("main").getByRole("button", { name: /^Web/ });
    await expect(web).toHaveAttribute("data-folder-color", "green");

    await web.click({ button: "right" });
    await page.getByRole("button", { name: "Folder color Red" }).click();
    await expect(page.getByRole("status")).toContainText("Folder color updated");
    await expect(page.getByRole("main").getByRole("button", { name: /^Web/ })).toHaveAttribute(
      "data-folder-color",
      "red",
    );
  });

  test("creates, assigns, shows and removes a tag", async ({ page }) => {
    const details = page.getByRole("complementary", { name: "Details" });
    await page.getByTitle("Brand Guidelines v4.docx").click();
    await expect(details).toContainText("Brand Guidelines v4.docx");

    await details.getByRole("button", { name: "Tag", exact: true }).click();
    await details.getByRole("textbox", { name: "New tag name" }).fill("Priority");
    await details.getByRole("button", { name: "Add", exact: true }).click();

    await expect(details.getByText("Priority", { exact: true })).toBeVisible();
    const row = page
      .getByTitle("Brand Guidelines v4.docx")
      .locator('xpath=ancestor::*[@role="row"]');
    await expect(row.getByText("Priority", { exact: true })).toBeVisible();

    await details.getByRole("button", { name: "Remove tag Priority" }).click();
    await expect(details.getByText("Priority", { exact: true })).toHaveCount(0);
    await expect(row.getByText("Priority", { exact: true })).toHaveCount(0);
  });

  test("opens the Search page filtered by a sidebar tag", async ({ page }) => {
    const sidebar = page.getByRole("complementary", { name: "Sidebar" });
    await sidebar.getByRole("region", { name: "Tags" }).getByRole("button", { name: "Client" }).click();

    await expect(page.getByRole("searchbox", { name: "Search query" })).toBeVisible();
    await expect(page.getByText("Tag: Client")).toBeVisible();
    await expect(page.getByText("2 results across 1 storage area", { exact: false })).toBeVisible();
    await expect(page.getByTitle("Brand Guidelines v4.docx")).toBeVisible();
  });
});
