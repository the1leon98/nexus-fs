import { expect, test } from "@playwright/test";

/**
 * File actions in the Explorer (S5-10).
 *
 * The suite runs against the fixture transport. It proves the safety rules as well as the happy
 * paths: Delete always asks first, the conflict dialog offers all three ways, and Ctrl+Z inside a
 * text field does not trigger a file action.
 */
test.describe("file actions", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/");
    await expect(
      page.getByRole("heading", { name: "Projects (D:)", level: 1 }),
    ).toBeVisible();
  });

  test("creates a folder and undoes it after warning that the folder goes away", async ({
    page,
  }) => {
    await page.getByRole("button", { name: "New folder" }).click();
    const dialog = page.getByRole("dialog", { name: "New folder" });
    await expect(dialog).toBeVisible();
    await dialog.getByLabel("Folder name").fill("Client Archive");
    await dialog.getByRole("button", { name: "Create folder" }).click();

    await expect(page.getByRole("status")).toContainText(
      "Created folder “Client Archive”",
    );
    await expect(
      page.getByRole("main").getByRole("button", { name: /^Client Archive/ }),
    ).toBeVisible();
    // The folder tree in the sidebar shows the new folder at once, too.
    await expect(
      page.getByRole("region", { name: "Folders" }).getByText("Client Archive"),
    ).toBeVisible();

    // Undo of a created folder warns that the whole folder goes to the recycle bin.
    await page
      .getByRole("status")
      .getByRole("button", { name: "Undo" })
      .click();
    const warning = page.getByRole("dialog", { name: "Undo this operation?" });
    await expect(warning).toBeVisible();
    await expect(warning).toContainText("whole folder");
    await warning.getByRole("button", { name: "Cancel" }).click();
    await expect(
      page.getByRole("main").getByRole("button", { name: /^Client Archive/ }),
    ).toBeVisible();

    // Confirming the warning really removes it.
    await page
      .getByRole("status")
      .getByRole("button", { name: "Undo" })
      .click();
    await page
      .getByRole("dialog", { name: "Undo this operation?" })
      .getByRole("button", { name: "Undo" })
      .click();
    await expect(page.getByRole("status")).toContainText(
      "The operation was undone.",
    );
    await expect(
      page.getByRole("main").getByRole("button", { name: /^Client Archive/ }),
    ).toHaveCount(0);
  });

  test("renames with F2 and ignores Delete and Ctrl+Z inside the rename field", async ({
    page,
  }) => {
    await page.getByTitle("Campaign Brief Q1.pdf").click();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("F2");

    const field = page.getByLabel("New name");
    await expect(field).toHaveValue("Campaign Brief Q1.pdf");
    await page.keyboard.press("Delete");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await page.keyboard.press("Control+z");
    await expect(page.getByRole("status")).toHaveCount(0);

    await field.fill("Campaign Brief Q2.pdf");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("status")).toContainText(
      "Renamed “Campaign Brief Q1.pdf” to “Campaign Brief Q2.pdf”",
    );
    await expect(page.getByTitle("Campaign Brief Q2.pdf")).toBeVisible();
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toHaveCount(0);
  });

  test("types a new folder name right away and closes dialogs with Escape", async ({
    page,
  }) => {
    // The name field owns the focus when the dialog opens.
    await page.getByRole("button", { name: "New folder" }).click();
    const dialog = page.getByRole("dialog", { name: "New folder" });
    await expect(dialog.getByLabel("Folder name")).toBeFocused();
    // The suggested name is selected, so typing replaces it.
    await page.keyboard.type("Typed");
    await expect(dialog.getByLabel("Folder name")).toHaveValue("Typed");
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);

    // Escape cancels the delete confirmation and keeps the file.
    await page.getByTitle("Campaign Brief Q1.pdf").click();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Delete");
    const confirm = page.getByRole("dialog", {
      name: "Move to the recycle bin?",
    });
    await expect(confirm).toBeVisible();
    await expect(confirm.getByRole("button", { name: "Cancel" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(confirm).toHaveCount(0);
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toBeVisible();
  });

  test("pastes a copied file into another folder", async ({ page }) => {
    await page.getByTitle("Campaign Brief Q1.pdf").click();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Control+c");
    await expect(page.getByRole("status")).toContainText(
      "1 entry ready to paste",
    );

    // The clipboard keeps the copied entry; the target folder does not have to contain it.
    await page
      .getByRole("main")
      .getByRole("button", { name: /^Logos/ })
      .dblclick();
    await expect(
      page.getByRole("heading", { name: "Logos", level: 1 }),
    ).toBeVisible();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Control+v");
    await expect(page.getByRole("status")).toContainText("Copied 1 entry");
  });

  test("offers skip, keep both and replace in the conflict dialog", async ({
    page,
  }) => {
    await page.getByTitle("Campaign Brief Q1.pdf").click();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Control+c");
    await expect(page.getByRole("status")).toContainText(
      "1 entry ready to paste",
    );

    // Skip: nothing changes.
    await page.keyboard.press("Control+v");
    const conflict = page.getByRole("dialog", { name: "Name already in use" });
    await expect(conflict).toBeVisible();
    await expect(conflict).toContainText("safety copy");
    await conflict.getByRole("button", { name: "Skip" }).click();
    await expect(page.getByRole("status")).toContainText(
      "Nothing was changed.",
    );
    await expect(page.getByTitle("Campaign Brief Q1 (2).pdf")).toHaveCount(0);

    // Keep both: the copy gets a numbered name.
    await page.keyboard.press("Control+v");
    await page
      .getByRole("dialog", { name: "Name already in use" })
      .getByRole("button", { name: "Keep both" })
      .click();
    await expect(page.getByTitle("Campaign Brief Q1 (2).pdf")).toBeVisible();

    // Replace: file over file, only after the hint about the safety copy.
    await page.keyboard.press("Control+v");
    await page
      .getByRole("dialog", { name: "Name already in use" })
      .getByRole("button", { name: "Replace" })
      .click();
    await expect(page.getByRole("status")).toContainText("Copied 1 entry");
  });

  test("moves a file with Ctrl+Shift+M and undoes it from Activity", async ({
    page,
  }) => {
    await page.getByTitle("Campaign Brief Q1.pdf").click();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Control+Shift+M");

    const move = page.getByRole("dialog", { name: "Move to folder" });
    await expect(move).toBeVisible();
    await move.getByRole("option", { name: "Logos" }).click();
    await move.getByRole("button", { name: "Move here" }).click();
    await expect(page.getByRole("status")).toContainText(/Moved 1 entry to/);
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toHaveCount(0);

    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Activity" })
      .click();
    await expect(
      page.getByRole("heading", { name: "Activity", level: 1 }),
    ).toBeVisible();

    const entry = page
      .locator("[data-op-id]")
      .filter({ hasText: "Move 1 entry to Logos" });
    await expect(entry).toBeVisible();
    await entry.getByRole("button", { name: /^Undo/ }).click();
    await expect(page.getByRole("status")).toContainText(
      "The operation was undone.",
    );

    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Explorer" })
      .click();
    await expect(page.getByTitle("Campaign Brief Q1.pdf")).toBeVisible();
  });

  test("asks before deleting and never offers an undo for a deletion", async ({
    page,
  }) => {
    await page.getByTitle("Budget Overview.xlsx").click();
    await page.getByRole("grid", { name: "Files" }).focus();
    await page.keyboard.press("Delete");

    const dialog = page.getByRole("dialog", {
      name: "Move to the recycle bin?",
    });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText(
      "Move 1 entry to the Windows recycle bin?",
    );
    await dialog.getByRole("button", { name: "Move to recycle bin" }).click();

    const toast = page.getByRole("status");
    await expect(toast).toContainText("can restore them in Windows Explorer");
    await expect(toast.getByRole("button", { name: "Undo" })).toHaveCount(0);
    await expect(page.getByTitle("Budget Overview.xlsx")).toHaveCount(0);
  });

  test("shows the operation details in Activity, including an unclear recovery", async ({
    page,
  }) => {
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Activity" })
      .click();
    await expect(
      page.getByRole("heading", { name: "Activity", level: 1 }),
    ).toBeVisible();

    const recovered = page
      .locator("[data-op-id]")
      .filter({ hasText: "Move scan_0041.pdf to Finance" });
    await expect(recovered).toContainText(
      "NEXUS could not tell whether this step ran. Please check the file yourself.",
    );
    await recovered.getByRole("button", { name: "Details" }).click();
    await expect(recovered).toContainText("move · failed");
    await expect(recovered).toContainText("Finance\\scan_0041.pdf");
  });
});
