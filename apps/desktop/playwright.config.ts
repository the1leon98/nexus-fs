import { defineConfig, devices } from "@playwright/test";

/**
 * Playwright configuration for the mocked UI tests.
 *
 * The tests drive the real React app against the Vite dev server with `VITE_NEXUS_MOCK=1`, so
 * every `nexus_call` is answered from `e2e/fixtures/` instead of a Tauri host (D-116).
 * The browser is the Chromium build shipped with Playwright (installed once with
 * `npm run test:ui:install`), not the Google Chrome installation on the machine. That keeps
 * screenshots and behaviour reproducible across machines without Chrome.
 */
const port = 1422;
const baseURL = `http://localhost:${port}`;

export default defineConfig({
  testDir: "./e2e",
  testMatch: "**/*.spec.ts",
  // Screenshots write checked-in files; they have their own config (`playwright.screenshots.config.ts`).
  testIgnore: "**/screenshots.spec.ts",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: "list",
  outputDir: "test-results",
  use: {
    baseURL,
    viewport: { width: 1440, height: 900 },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  // The device preset carries its own 1280×720 viewport; keep the shell viewport at 1440×900 so
  // UI tests and the later screenshot automation (S1-12) render the same size.
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"], viewport: { width: 1440, height: 900 } },
    },
  ],
  webServer: {
    command: `npm run dev -- --port ${port} --strictPort`,
    url: baseURL,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
    env: { VITE_NEXUS_MOCK: "1", VITE_NEXUS_MOCK_EVENTS: "1" },
  },
});
