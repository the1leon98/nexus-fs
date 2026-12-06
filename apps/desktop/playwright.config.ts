import { defineConfig, devices } from "@playwright/test";

/**
 * Playwright configuration for the mocked UI tests.
 *
 * The tests drive the real React app against the Vite dev server with `VITE_NEXUS_MOCK=1`, so
 * every `nexus_call` is answered from `e2e/fixtures/` instead of a Tauri host (D-116).
 * The browser is the installed Google Chrome; Playwright does not download a browser bundle.
 */
const port = 1422;
const baseURL = `http://localhost:${port}`;

export default defineConfig({
  testDir: "./e2e",
  testMatch: "**/*.spec.ts",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: "list",
  outputDir: "test-results",
  use: {
    baseURL,
    channel: "chrome",
    viewport: { width: 1440, height: 900 },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [{ name: "chrome", use: { ...devices["Desktop Chrome"], channel: "chrome" } }],
  webServer: {
    command: `npm run dev -- --port ${port} --strictPort`,
    url: baseURL,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
    env: { VITE_NEXUS_MOCK: "1" },
  },
});
