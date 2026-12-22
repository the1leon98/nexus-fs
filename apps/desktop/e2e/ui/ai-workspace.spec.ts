import { expect, test } from "@playwright/test";

/**
 * AI Workspace, preview, cloud confirmation and provider settings (S7-04).
 *
 * The mocked core keeps providers, root switches and the context preview in memory for the
 * browser session and streams a deterministic answer through the event channel.
 */
test.describe("AI workspace and providers", () => {
  test("loads the AI Workspace with providers, context picker and preview", async ({
    page,
  }) => {
    await page.goto("/");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "AI Workspace" })
      .click();

    await expect(page.getByRole("heading", { name: "AI Workspace", level: 1 })).toBeAttached();
    await expect(page.getByRole("heading", { name: "Model" })).toBeVisible();
    await expect(
      page.getByRole("button", { name: /Llama 3\.1 8B/ }),
    ).toContainText("Runs on this PC");
    await expect(
      page.getByRole("button", { name: /Anthropic Claude/ }),
    ).toContainText("Sent to Anthropic Claude over an encrypted connection");

    await page.getByRole("button", { name: "Add files" }).click();
    const picker = page.getByRole("dialog", { name: "Add files to context" });
    await picker.getByLabel("color-tokens.json").check();
    await picker.getByLabel("Brand Guidelines v4.docx").check();
    await picker.getByRole("button", { name: "Add 2 files" }).click();

    const preview = page.getByRole("region", { name: "Before you send" });
    await expect(preview).toContainText("color-tokens.json");
    await expect(preview).toContainText("Brand Guidelines v4.docx");
    await expect(preview).toContainText("Not UTF-8 text");
    await expect(preview).toContainText("Leaves this PC");
    await expect(page.getByText(/1 file · 12 KB will be sent to Llama 3\.1 8B \(Local\)/)).toBeVisible();

    // A cloud provider without the root switch blocks sending and links to the setting.
    await expect(page.getByRole("note")).toHaveCount(0);
    await page.getByRole("button", { name: /Anthropic Claude/ }).click();
    await expect(page.getByRole("note")).toContainText("Experimental");
    await expect(preview).toContainText("Cloud AI may not read contents of a storage area yet");
    await page.getByLabel("Message").fill("Can you read this?");
    await expect(page.getByRole("button", { name: "Send" })).toBeDisabled();
    await expect(preview.getByRole("button", { name: "Open Storage areas" })).toBeVisible();
  });

  test("adds files from the Explorer selection to the AI context", async ({ page }) => {
    await page.goto("/");
    await page.getByTitle("color-tokens.json").click({ button: "right" });
    const menu = page.getByRole("menu", { name: "File actions" });
    await expect(menu).toBeVisible();
    await menu.getByRole("menuitem", { name: "Add to AI context" }).click();

    await expect(page.getByRole("heading", { name: "AI Workspace", level: 1 })).toBeAttached();
    await expect(page.getByRole("region", { name: "Context" })).toContainText(
      "color-tokens.json",
    );
    await expect(page.getByRole("region", { name: "Before you send" })).toContainText(
      "color-tokens.json",
    );
  });

  test("confirms a cloud file send before streaming the answer", async ({ page }) => {
    await page.goto("/");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Settings" })
      .click();
    await page.getByRole("button", { name: "Storage areas" }).click();
    const toggle = page.getByLabel("Cloud AI may read contents for Projects (D:)");
    await expect(toggle).not.toBeChecked();
    await toggle.click();
    const confirmRoot = page.getByRole("dialog", {
      name: "Allow cloud AI to read contents?",
    });
    await confirmRoot.getByRole("button", { name: "Allow cloud access" }).click();
    await expect(toggle).toBeChecked();

    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "AI Workspace" })
      .click();
    await page.getByRole("button", { name: /Anthropic Claude/ }).click();
    await page.getByRole("button", { name: "Add files" }).click();
    const picker = page.getByRole("dialog", { name: "Add files to context" });
    await picker.getByLabel("color-tokens.json").check();
    await picker.getByRole("button", { name: "Add 1 file" }).click();

    await page.getByLabel("Message").fill("What changed in v4?");
    await page.getByRole("button", { name: "Send" }).click();
    const confirm = page.getByRole("dialog", {
      name: "Send file contents to the cloud?",
    });
    await expect(confirm).toBeVisible();
    await expect(page.getByRole("log", { name: "Conversation" })).not.toContainText(
      "Three substantive changes",
    );
    await confirm.getByRole("button", { name: "Send files" }).click();

    const conversation = page.getByRole("log", { name: "Conversation" });
    await expect(conversation).toContainText("Three substantive changes in v4", {
      timeout: 10_000,
    });
    await expect(conversation).toContainText("Anthropic Claude · Cloud");
  });

  test("loads AI providers and saves a key without showing it again", async ({ page }) => {
    await page.goto("/");
    await page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("button", { name: "Settings" })
      .click();
    await page.getByRole("button", { name: "AI providers" }).click();
    await expect(page.getByRole("heading", { name: "AI providers" })).toBeVisible();
    await expect(page.getByRole("button", { name: /Llama 3\.1 8B/ })).toBeVisible();
    await expect(page.getByText("Configured providers")).toBeVisible();

    await page.getByRole("button", { name: /Anthropic Claude/ }).click();
    await expect(page.getByRole("form", { name: "Edit provider" }).getByRole("note")).toContainText(
      "Experimental",
    );
    await page.getByRole("button", { name: /Llama 3\.1 8B/ }).click();
    await expect(page.getByRole("form", { name: "Edit provider" }).getByRole("note")).toHaveCount(0);

    await page.getByRole("button", { name: "New provider" }).click();
    const form = page.getByRole("form", { name: "New provider" });
    await expect(form.getByRole("note")).toHaveCount(0);
    await form.getByLabel("Locality").selectOption("cloud");
    await expect(form.getByRole("note")).toContainText("Experimental");
    await form.getByLabel("Locality").selectOption("local");
    await form.getByLabel("Provider ID").fill("local-test");
    await form.getByLabel("Name").fill("Local Test");
    await form.getByLabel("Base URL").fill("http://127.0.0.1:11434/v1");
    await form.getByLabel("Model").fill("mistral:7b");
    const keyField = form.getByLabel("API key");
    await expect(keyField).toHaveAttribute("type", "password");
    await keyField.fill("sk-test-NEXUS-DO-NOT-LOG");
    await form.getByRole("button", { name: "Save provider" }).click();

    await expect(page.getByText('Saved provider "Local Test".')).toBeVisible();
    await expect(page.getByLabel("API key")).toHaveValue("");
    await expect(page.getByText("Key stored").first()).toBeVisible();
    await expect(page.locator("body")).not.toContainText("sk-test-NEXUS-DO-NOT-LOG");
  });
});
