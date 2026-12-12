import { expect, test } from "@playwright/test";

/**
 * Projects (S5-11): a virtual collection is created in the sidebar, filled from the Explorer
 * context menu, shown on the project page and emptied again. No file moves.
 */
test.describe("projects", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
    await expect(
      page.getByRole("heading", { name: "Projects (D:)", level: 1 }),
    ).toBeVisible();
  });

  test("creates a project, adds a file, shows it and removes it", async ({ page }) => {
    const sidebar = page.getByRole("complementary", { name: "Sidebar" });

    await sidebar.getByRole("button", { name: "New project" }).click();
    const create = page.getByRole("dialog", { name: "New project" });
    await create.getByLabel("Project name").fill("Research");
    await create.getByRole("button", { name: "Create project" }).click();

    await expect(page.getByRole("heading", { name: "Research", level: 1 })).toBeVisible();
    await expect(sidebar).toContainText("Research");

    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Explorer" })
      .click();
    await page.getByTitle("Campaign Brief Q1.pdf").click({ button: "right" });
    await page.getByRole("menuitem", { name: "Add to project" }).click();

    const add = page.getByRole("dialog", { name: "Add to project" });
    await expect(add).toContainText("The files stay where they are");
    await add.getByRole("button", { name: /^Research/ }).click();
    await expect(page.getByRole("status")).toContainText("Added to “Research”");
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toBeVisible();

    await sidebar.getByRole("button", { name: /^Research/ }).click();
    const main = page.getByRole("main");
    await expect(page.getByRole("heading", { name: "Research", level: 1 })).toBeVisible();
    await expect(main).toContainText("Campaign Brief Q1.pdf");

    await main.getByRole("button", { name: "Remove Campaign Brief Q1.pdf" }).click();
    await expect(main).not.toContainText("Campaign Brief Q1.pdf");
  });
});
