import { chromium, expect } from "@playwright/test";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import readline from "node:readline";

/**
 * End-to-end flows against the built desktop app (S8-02, D-116).
 *
 * The PowerShell wrapper (`scripts/e2e-app.ps1`) starts `nexusd.exe` and `nexus-desktop.exe`
 * with a temporary data folder and a temporary storage area, opens the WebView2 remote debugging
 * port through its environment variable and passes the CDP endpoint here. This script drives the
 * real React UI, the real Tauri host and the real service; only the AI provider is a local mock
 * HTTP server on 127.0.0.1.
 *
 * The Windows folder dialog is never opened: the storage area is prepared on disk and added
 * through the app's own host command before the UI flow starts.
 */

const args = new Map();
for (let index = 2; index < process.argv.length; index += 2) {
  const name = process.argv[index];
  const value = process.argv[index + 1];
  if (!name?.startsWith("--") || value === undefined) {
    throw new Error(`Unexpected argument: ${name ?? ""}`);
  }
  args.set(name.slice(2), value);
}

function required(name) {
  const value = args.get(name);
  if (value === undefined || value.length === 0) {
    throw new Error(`Missing argument --${name}`);
  }
  return value;
}

const cdpEndpoint = args.get("cdp") ?? "http://127.0.0.1:9333";
const areaPath = path.resolve(required("area"));
const dataDir = path.resolve(required("data-dir"));
const mcpExecutable = path.resolve(required("mcp"));
const pwsh = args.get("pwsh") ?? "pwsh";

const DISPLAY_NAME = "S8-02 Test Area";
const NOTES_FILE = "notes.txt";
const NOTES_INITIAL = "hello from the NEXUS end-to-end test";
const NOTES_APPROVED = "hello approved from the NEXUS end-to-end test";
const RENAME_OLD = "rename-me.txt";
const RENAME_NEW = "renamed.txt";
const TRASH_FILE = "trash-me.txt";

function step(message) {
  console.log(`[e2e] ${message}`);
}

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

/** Starts the local OpenAI-compatible mock server on a loopback port. */
async function startMockProvider() {
  const requests = [];
  const server = http.createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      const body = Buffer.concat(chunks).toString("utf8");
      if (request.method === "GET" && request.url === "/v1/models") {
        response.writeHead(200, { "Content-Type": "application/json" });
        response.end(
          JSON.stringify({
            object: "list",
            data: [{ id: "mock-model", object: "model" }],
          }),
        );
        return;
      }
      if (request.method === "POST" && request.url === "/v1/chat/completions") {
        let parsed = {};
        try {
          parsed = JSON.parse(body);
        } catch {
          parsed = {};
        }
        requests.push({ headers: request.headers, body: parsed });
        response.writeHead(200, {
          "Content-Type": "text/event-stream",
          "Cache-Control": "no-cache",
          Connection: "keep-alive",
        });
        response.write(
          `data: ${JSON.stringify({ choices: [{ delta: { content: "Hello " } }] })}\n\n`,
        );
        setTimeout(() => {
          response.write(
            `data: ${JSON.stringify({ choices: [{ delta: { content: "from mock" } }] })}\n\n`,
          );
          response.write("data: [DONE]\n\n");
          response.end();
        }, 40);
        return;
      }
      response.writeHead(404, { "Content-Type": "application/json" });
      response.end("{}");
    });
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const address = server.address();
  if (address === null || typeof address === "string") {
    throw new Error("The mock provider did not get a port");
  }
  return {
    port: address.port,
    requests,
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections?.();
        server.close(() => resolve());
      }),
  };
}

/** Lists the entries in the Windows Recycle Bin that were deleted from the test area. */
function recycleItemsFrom(area) {
  const script = `
$ErrorActionPreference = 'Stop'
$area = [System.IO.Path]::GetFullPath($env:NEXUS_E2E_AREA).TrimEnd('\\')
$shell = New-Object -ComObject Shell.Application
$items = @()
foreach ($item in $shell.Namespace(10).Items()) {
  try {
    $from = [string]$item.ExtendedProperty('System.Recycle.DeletedFrom')
    if ($from.Length -gt 0 -and $from.TrimEnd('\\').Equals($area, [System.StringComparison]::OrdinalIgnoreCase)) {
      $items += [pscustomobject]@{ name = [string]$item.Name; path = [string]$item.Path }
    }
  } catch {}
}
@{ items = @($items) } | ConvertTo-Json -Depth 4 -Compress
`;
  const output = execFileSync(
    pwsh,
    ["-NoProfile", "-NonInteractive", "-Command", script],
    {
      encoding: "utf8",
      env: { ...process.env, NEXUS_E2E_AREA: area },
      timeout: 30_000,
    },
  );
  const parsed = JSON.parse(output.replace(/^\uFEFF/, "").trim());
  return Array.isArray(parsed.items) ? parsed.items : [];
}

/** Minimal MCP stdio client for `nexus-mcp`. */
class McpClient {
  constructor(executable, profile, dataDirPath) {
    this.nextId = 1;
    this.pending = new Map();
    this.stderr = "";
    this.child = spawn(executable, ["--profile", profile], {
      env: { ...process.env, NEXUS_DATA_DIR: dataDirPath },
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.child.stderr.on("data", (chunk) => {
      this.stderr += chunk.toString("utf8");
    });
    const lines = readline.createInterface({ input: this.child.stdout });
    lines.on("line", (line) => {
      const trimmed = line.trim();
      if (trimmed.length === 0) {
        return;
      }
      let message;
      try {
        message = JSON.parse(trimmed);
      } catch {
        return;
      }
      if (message.id !== undefined && this.pending.has(message.id)) {
        const entry = this.pending.get(message.id);
        this.pending.delete(message.id);
        clearTimeout(entry.timer);
        entry.resolve(message);
      }
    });
    this.child.on("exit", (code) => {
      for (const entry of this.pending.values()) {
        clearTimeout(entry.timer);
        entry.reject(
          new Error(
            `nexus-mcp exited (code ${code ?? "unknown"}): ${this.stderr.trim()}`,
          ),
        );
      }
      this.pending.clear();
    });
  }

  send(message) {
    this.child.stdin.write(`${JSON.stringify(message)}\n`);
  }

  request(method, params) {
    const id = this.nextId;
    this.nextId += 1;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(
          new Error(`MCP request ${method} timed out: ${this.stderr.trim()}`),
        );
      }, 30_000);
      this.pending.set(id, { resolve, reject, timer });
      this.send({ jsonrpc: "2.0", id, method, params });
    });
  }

  async initialize() {
    const response = await this.request("initialize", {
      protocolVersion: "2024-11-05",
      capabilities: {},
      clientInfo: { name: "nexus-e2e", version: "0.1.0" },
    });
    assert(
      response.result !== undefined,
      `MCP initialize failed: ${JSON.stringify(response)}`,
    );
    this.send({ jsonrpc: "2.0", method: "notifications/initialized" });
  }

  async callTool(name, toolArgs) {
    const response = await this.request("tools/call", {
      name,
      arguments: toolArgs,
    });
    assert(
      response.error === undefined,
      `MCP ${name} failed: ${JSON.stringify(response.error)}`,
    );
    const result = response.result;
    const text = result?.content?.[0]?.text;
    assert(typeof text === "string", `MCP ${name} returned no text payload`);
    const payload = JSON.parse(text);
    assert(
      result.isError !== true,
      `MCP ${name} returned an error: ${JSON.stringify(payload)}`,
    );
    return payload;
  }

  async close() {
    if (this.child.exitCode !== null) {
      return;
    }
    await new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.child.kill();
        resolve();
      }, 3_000);
      this.child.once("exit", () => {
        clearTimeout(timer);
        resolve();
      });
      this.child.stdin.end();
    });
  }
}

let mock = null;
let mcp = null;
let browser = null;

try {
  // ---- Start the mock provider and connect to the running app -----------------------------
  mock = await startMockProvider();
  step(`mock provider listens on 127.0.0.1:${mock.port}`);

  browser = await chromium.connectOverCDP(cdpEndpoint);
  const context = browser.contexts()[0];
  if (!context) {
    throw new Error("CDP endpoint has no browser context");
  }
  const pages = context.pages();
  const page =
    pages.find((candidate) =>
      candidate.url().startsWith("http://tauri.localhost"),
    ) ?? pages[0];
  if (!page) {
    throw new Error("The desktop window has no page");
  }
  await page.waitForLoadState("domcontentloaded");
  await expect(
    page.getByRole("complementary", { name: "Sidebar" }),
  ).toBeVisible({
    timeout: 30_000,
  });
  step(`connected to ${await page.title()} at ${page.url()}`);

  // ---- Preparation: add the already created storage area through the host -----------------
  const added = await page.evaluate(
    async ({ area, displayName }) =>
      await window.__TAURI_INTERNALS__.invoke("nexus_call", {
        request: {
          jsonrpc: "2.0",
          id: 1,
          method: "roots.add",
          params: { path: area, display_name: displayName },
        },
      }),
    { area: areaPath, displayName: DISPLAY_NAME },
  );
  assert(
    added?.result?.root_id !== undefined,
    `roots.add failed: ${JSON.stringify(added)}`,
  );
  const rootId = added.result.root_id;
  step(`storage area ready (${rootId})`);

  await page.reload({ waitUntil: "domcontentloaded" });
  const sidebar = page.getByRole("complementary", { name: "Sidebar" });
  const storageButton = sidebar.getByRole("button", {
    name: new RegExp(DISPLAY_NAME),
  });
  await expect(storageButton).toBeVisible({ timeout: 30_000 });

  // ---- 1. Open the storage area ------------------------------------------------------------
  await storageButton.click();
  await expect(
    page.getByRole("heading", { name: DISPLAY_NAME, level: 1 }),
  ).toBeVisible();
  await expect(page.getByTitle(NOTES_FILE)).toBeVisible();
  await expect(page.getByTitle(RENAME_OLD)).toBeVisible();
  await expect(page.getByTitle(TRASH_FILE)).toBeVisible();
  await expect(page.getByRole("contentinfo")).toContainText("Indexed", {
    timeout: 60_000,
  });
  step("storage area opened and indexed");

  // ---- 2. Search ----------------------------------------------------------------------------
  await page.keyboard.press("Control+k");
  const searchField = page.getByRole("searchbox", { name: "Search query" });
  await expect(searchField).toBeFocused();
  await searchField.fill("notes");
  const results = page.getByRole("list", { name: "Search results" });
  await expect(results.getByTitle(NOTES_FILE)).toBeVisible({ timeout: 20_000 });
  step("search found notes.txt");

  // ---- 3. Rename and undo -------------------------------------------------------------------
  await storageButton.click();
  await expect(
    page.getByRole("heading", { name: DISPLAY_NAME, level: 1 }),
  ).toBeVisible();
  await page.getByTitle(RENAME_OLD).click();
  await page.getByRole("grid", { name: "Files" }).focus();
  await page.keyboard.press("F2");
  const renameField = page.getByLabel("New name");
  await expect(renameField).toHaveValue(RENAME_OLD);
  await renameField.fill(RENAME_NEW);
  await page.keyboard.press("Enter");

  const toast = page.getByRole("status");
  await expect(toast).toContainText(
    /Renamed .+rename-me\.txt.+ to .+renamed\.txt/,
  );
  await expect(page.getByTitle(RENAME_NEW)).toBeVisible();
  await expect(page.getByTitle(RENAME_OLD)).toHaveCount(0);
  assert(
    fs.existsSync(path.join(areaPath, RENAME_NEW)) &&
      !fs.existsSync(path.join(areaPath, RENAME_OLD)),
    "rename was not applied on disk",
  );

  await toast.getByRole("button", { name: "Undo" }).click();
  await expect(toast).toContainText("The operation was undone.");
  await expect(page.getByTitle(RENAME_OLD)).toBeVisible();
  await expect(page.getByTitle(RENAME_NEW)).toHaveCount(0);
  assert(
    fs.existsSync(path.join(areaPath, RENAME_OLD)) &&
      !fs.existsSync(path.join(areaPath, RENAME_NEW)),
    "undo did not restore the old file name on disk",
  );
  step("rename and undo verified on disk");

  // ---- 4. Recycle bin -----------------------------------------------------------------------
  await page.getByTitle(TRASH_FILE).click();
  await page.getByRole("grid", { name: "Files" }).focus();
  await page.keyboard.press("Delete");
  const confirm = page.getByRole("dialog", {
    name: "Move to the recycle bin?",
  });
  await expect(confirm).toBeVisible();
  await confirm.getByRole("button", { name: "Move to recycle bin" }).click();
  await expect(toast).toContainText(
    "Moved 1 entry to the recycle bin. You can restore them in Windows Explorer.",
  );
  await expect(page.getByTitle(TRASH_FILE)).toHaveCount(0);
  await expect(toast.getByRole("button", { name: "Undo" })).toHaveCount(0);
  assert(
    !fs.existsSync(path.join(areaPath, TRASH_FILE)),
    "delete left the file in the storage area",
  );

  const recycleDeadline = Date.now() + 15_000;
  let recycled = [];
  while (Date.now() < recycleDeadline) {
    recycled = recycleItemsFrom(areaPath);
    if (recycled.length > 0) {
      break;
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  assert(
    recycled.length > 0,
    "delete did not put the file into the Windows Recycle Bin",
  );
  step(`recycle bin holds ${recycled.map((entry) => entry.name).join(", ")}`);

  // ---- 5. Agent approval --------------------------------------------------------------------
  const primaryNav = page.getByRole("navigation", { name: "Primary" });
  await primaryNav.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "AI agents" })).toBeVisible();
  await page.getByRole("button", { name: "New agent" }).click();
  const agentForm = page.getByRole("form", { name: "New agent" });
  await agentForm.getByLabel("Agent ID").fill("e2e-agent");
  await agentForm.getByLabel("Display name").fill("E2E Agent");
  await agentForm.getByRole("button", { name: "Create agent" }).click();
  await expect(page.getByText('Created agent "E2E Agent".')).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Folder permissions for E2E Agent" }),
  ).toBeVisible();
  const access = page.getByRole("group", {
    name: `Access for ${DISPLAY_NAME}`,
  });
  const propose = access.getByRole("button", {
    name: "Read + propose changes",
  });
  await propose.click();
  await expect(propose).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("Folder access updated.")).toBeVisible();
  step("agent profile created and folder access granted");

  mcp = new McpClient(mcpExecutable, "e2e-agent", dataDir);
  await mcp.initialize();
  const read = await mcp.callTool("read_file", {
    target: { root_id: rootId, rel_path: NOTES_FILE },
  });
  assert(
    typeof read.hash === "string" && read.hash.startsWith("blake3:"),
    `read_file returned no content hash: ${JSON.stringify(read)}`,
  );
  const edit = await mcp.callTool("edit_file", {
    target: { root_id: rootId, rel_path: NOTES_FILE },
    reason: "E2E approval test",
    expected_hash: read.hash,
    edits: [{ old_text: "hello", new_text: "hello approved" }],
  });
  assert(
    edit.status === "pending_approval" &&
      typeof edit.approval_id === "string" &&
      typeof edit.op_id === "string",
    `edit_file was not queued for approval: ${JSON.stringify(edit)}`,
  );
  assert(
    fs.readFileSync(path.join(areaPath, NOTES_FILE), "utf8") === NOTES_INITIAL,
    "the file changed before approval",
  );

  await primaryNav.getByRole("button", { name: "Activity" }).click();
  const card = page.locator(`[data-approval-id="${edit.approval_id}"]`);
  await expect(card).toBeVisible({ timeout: 20_000 });
  await expect(card).toContainText("Edit file content");
  await card
    .getByRole("button", { name: "Approve E2E Agent's change" })
    .click();
  await expect(toast).toContainText("change applied");
  await expect
    .poll(() => fs.readFileSync(path.join(areaPath, NOTES_FILE), "utf8"), {
      timeout: 10_000,
    })
    .toBe(NOTES_APPROVED);
  const operation = await mcp.callTool("get_operation", {
    op_id: edit.op_id,
  });
  assert(
    operation.operation?.status === "succeeded",
    `approved operation did not succeed: ${JSON.stringify(operation)}`,
  );
  await mcp.close();
  mcp = null;
  step("agent change approved and applied");

  // ---- 6. Local AI chat against the mock server ---------------------------------------------
  await primaryNav.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "AI agents" })).toBeVisible();
  await page
    .getByRole("navigation", { name: "Settings sections" })
    .getByRole("button", { name: "AI providers" })
    .click();
  await expect(
    page.getByRole("heading", { name: "AI providers" }),
  ).toBeVisible();

  const providerForm = page.getByRole("form", { name: "New provider" });
  await expect(providerForm).toBeVisible();
  await providerForm.getByLabel("Provider ID").fill("mock-local");
  await providerForm.getByLabel("Name").fill("Mock Local");
  await providerForm
    .getByLabel("Base URL")
    .fill(`http://127.0.0.1:${mock.port}`);
  await providerForm.getByLabel("Model").fill("mock-model");
  await providerForm.getByRole("button", { name: "Save provider" }).click();
  await expect(page.getByText('Saved provider "Mock Local".')).toBeVisible();

  await page.getByRole("button", { name: "Test", exact: true }).click();
  await expect(page.getByText(/Connection OK/)).toBeVisible({
    timeout: 15_000,
  });

  await primaryNav.getByRole("button", { name: "AI Workspace" }).click();
  await expect(
    page.getByRole("heading", { name: "AI Workspace", level: 1 }),
  ).toBeAttached();
  const providerButton = page.getByRole("button", { name: /Mock Local/ });
  await expect(providerButton).toBeVisible({ timeout: 15_000 });
  await expect(providerButton).toContainText("Runs on this PC");

  await page.getByLabel("Message").fill("Hello local model");
  await page.getByRole("button", { name: "Send" }).click();
  const conversation = page.getByRole("log", { name: "Conversation" });
  await expect(conversation).toContainText("Hello from mock", {
    timeout: 20_000,
  });
  await expect(conversation).toContainText("Hello local model");

  assert(
    mock.requests.length === 1,
    `expected one chat request at the mock provider, got ${mock.requests.length}`,
  );
  const chatRequest = mock.requests[0];
  assert(
    chatRequest.body.model === "mock-model" && chatRequest.body.stream === true,
    `unexpected mock request: ${JSON.stringify(chatRequest.body)}`,
  );
  const lastMessage = chatRequest.body.messages?.at(-1);
  assert(
    lastMessage?.role === "user" &&
      lastMessage?.content === "Hello local model",
    `the prompt did not reach the mock provider: ${JSON.stringify(chatRequest.body.messages)}`,
  );
  step("local AI chat streamed the mock answer");

  console.log("[e2e] all flows passed");
} catch (error) {
  console.error(
    `[e2e] failed: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`,
  );
  process.exitCode = 1;
} finally {
  if (mcp !== null) {
    await mcp.close().catch(() => {});
  }
  if (browser !== null) {
    await browser.close().catch(() => {});
  }
  if (mock !== null) {
    await mock.close().catch(() => {});
  }
}
