import { chromium } from "@playwright/test";

/**
 * CDP spike: read the title of the running desktop window over WebView2 remote debugging.
 *
 * Start the built app first (PowerShell):
 *
 *   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
 *   .\nexus-desktop.exe
 *
 * Then run `node e2e/app/spike.mjs [endpoint]`. The script only reads; it changes nothing.
 */
const endpoint = process.argv[2] ?? "http://127.0.0.1:9222";

try {
  const browser = await chromium.connectOverCDP(endpoint);
  const context = browser.contexts()[0];
  if (!context) {
    throw new Error("CDP endpoint has no browser context");
  }

  const page = context.pages()[0] ?? (await context.newPage());
  console.log(`endpoint: ${endpoint}`);
  console.log(`title: ${await page.title()}`);
  console.log(`url: ${page.url()}`);

  await browser.close();
} catch (error) {
  console.error(`CDP spike failed: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
