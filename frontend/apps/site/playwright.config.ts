import { defineConfig } from "@playwright/test";

/**
 * Smoke tests. Uses the installed Google Chrome (channel "chrome"), so no
 * browser download is needed; run `npx playwright install chromium` and drop
 * the channel to use Playwright's own build instead.
 *
 * Set PLAYWRIGHT_BASE_URL to test a server that is already running. Otherwise
 * the config builds the app and starts it on port 3210.
 */
const external = process.env.PLAYWRIGHT_BASE_URL;
const baseURL = external ?? "http://localhost:3210";

export default defineConfig({
  testDir: "e2e",
  timeout: 60_000,
  fullyParallel: true,
  reporter: [["list"]],
  use: { baseURL, channel: "chrome", trace: "retain-on-failure" },
  webServer: external
    ? undefined
    : { command: "pnpm build && pnpm exec next start --port 3210", url: baseURL, timeout: 300_000, reuseExistingServer: true },
});
