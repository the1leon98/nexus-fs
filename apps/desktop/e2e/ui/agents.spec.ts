import { expect, test } from "@playwright/test";

/**
 * Agent profiles, folder permissions and approval cards (S6-07).
 *
 * The mocked core stores profiles, grants and approvals in memory for the browser session, so the
 * settings flow and the approval decisions are real client calls against the fixture transport.
 */
test.describe("agents and approvals", () => {
  test("creates an agent profile, assigns a folder and changes its access level", async ({
    page,
  }) => {
    await page.goto("/");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Settings" })
      .click();
    await expect(page.getByRole("heading", { name: "AI agents" })).toBeVisible();

    await page.getByRole("button", { name: "New agent" }).click();
    const form = page.getByRole("form", { name: "New agent" });
    await form.getByLabel("Agent ID").fill("reviewer");
    await form.getByLabel("Display name").fill("Reviewer");
    await form.getByRole("button", { name: "Create agent" }).click();

    await expect(page.getByRole("status")).toContainText('Created agent "Reviewer".');
    await expect(
      page.getByRole("heading", { name: "Folder permissions for Reviewer" }),
    ).toBeVisible();

    const access = page.getByRole("group", { name: "Access for Projects (D:)" });
    const noAccess = access.getByRole("button", { name: "No access" });
    const read = access.getByRole("button", { name: "Read", exact: true });
    const propose = access.getByRole("button", {
      name: "Read + propose changes",
    });
    await expect(noAccess).toHaveAttribute("aria-pressed", "true");

    await read.click();
    await expect(read).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("status")).toContainText("Folder access updated.");

    await propose.click();
    await expect(propose).toHaveAttribute("aria-pressed", "true");
    await expect(access.getByRole("button", { name: /delete/i })).toHaveCount(0);
  });

  test("shows a new approval card from an event, approves it and offers Undo", async ({
    page,
  }) => {
    await page.goto("/?mock-approval-event=1");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Activity" })
      .click();

    await expect(page.getByLabel("1 pending approvals")).toBeVisible();
    const card = page.locator('[data-approval-id="approval-scribe-live"]');
    await expect(card).toBeVisible();
    await expect(card).toContainText("Tightened the hero copy and fixed 3 spelling errors.");
    await expect(card).toContainText("claimed by the client");

    await card.getByRole("button", { name: "Approve Scribe's change" }).click();
    const toast = page.getByRole("status");
    await expect(toast).toContainText("Approved — Scribe's change applied");
    await expect(toast.getByRole("button", { name: "Undo" })).toBeVisible();
    await expect(page.getByLabel("0 pending approvals")).toBeVisible();

    await toast.getByRole("button", { name: "Undo" }).click();
    await expect(page.getByRole("status")).toContainText(
      "The approved change was undone.",
    );
  });

  test("rejects an approval from the default list", async ({ page }) => {
    await page.goto("/");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Activity" })
      .click();

    await expect(page.getByLabel("3 pending approvals")).toBeVisible();
    const card = page.locator('[data-approval-id="approval-scribe"]');
    await expect(card).toBeVisible();
    await card.getByRole("button", { name: "Reject Scribe's change" }).click();

    await expect(page.getByRole("status")).toContainText(
      "Rejected Scribe's change.",
    );
    await expect(page.getByLabel("2 pending approvals")).toBeVisible();
    await expect(card).toHaveCount(0);
  });

  test("shows the audit list in a tab and filters it", async ({ page }) => {
    await page.goto("/");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Activity" })
      .click();

    await page.getByRole("tab", { name: "Audit" }).click();
    const audit = page.getByRole("region", { name: "Audit" });
    await expect(audit).toBeVisible();
    await expect(audit.locator("[data-audit-id]")).toHaveCount(7);

    await audit.getByLabel("Event type").selectOption("permission_denied");
    await expect(audit.locator("[data-audit-id]")).toHaveCount(1);
    await expect(audit.locator("[data-audit-id]")).toContainText("Curator");
    await expect(audit.locator("[data-audit-id]")).toContainText("Permission denied");
    await expect(audit.locator("[data-audit-id]")).toContainText("files.read");

    await audit.getByLabel("Event type").selectOption("all");
    await audit.getByLabel("Filter by caller").selectOption("agent:scribe");
    await expect(audit.locator("[data-audit-id]")).toHaveCount(2);
    await expect(audit.locator("[data-audit-id]").first()).toContainText("Scribe");

    await audit.getByLabel("Filter by caller").selectOption("all");
    await audit.getByLabel("Time range").selectOption("hour");
    await expect(audit.locator("[data-audit-id]")).toHaveCount(6);
  });
});
