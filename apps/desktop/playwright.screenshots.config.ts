import { defineConfig, devices } from "@playwright/test";

/**
 * Playwright configuration for the reproducible screenshots in `docs/screenshots/`.
 *
 * The screenshots render the real React app against the fixture transport (`VITE_NEXUS_MOCK=1`)
 * on the demo data, so no real folder names or paths can appear. The viewport matches the desktop
 * window (1440x900) and the device scale factor of 2 produces retina-quality PNGs.
 *
 * This config is separate from `playwright.config.ts` on purpose: `npm run test:ui` should test the
 * UI without rewriting the checked-in screenshots on every run. Use `npm run screenshots` instead.
 */
const port = 1423;
const baseURL = `http://localhost:${port}`;

export default defineConfig({
  testDir: "./e2e",
  testMatch: "**/screenshots.spec.ts",
  fullyParallel: false,
  forbidOnly: true,
  retries: 0,
  reporter: "list",
  outputDir: "test-results/screenshots",
  use: {
    baseURL,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 2,
    trace: "off",
    screenshot: "off",
  },
  projects: [
    {
      name: "screenshots",
      use: {
        ...devices["Desktop Chrome"],
        viewport: { width: 1440, height: 900 },
        deviceScaleFactor: 2,
      },
    },
  ],
  webServer: {
    command: `npm run dev -- --port ${port} --strictPort`,
    url: baseURL,
    // Fail instead of reusing a server that was started without the mock transport.
    reuseExistingServer: false,
    timeout: 120_000,
    env: { VITE_NEXUS_MOCK: "1", VITE_NEXUS_MOCK_EVENTS: "1" },
  },
});
