import { defineConfig } from "@playwright/test";
import { STUB_PORT, STUB_TOKEN, STUB_URL } from "./e2e/fixtures/stub-config";

/**
 * Smoke tests. Uses the installed Google Chrome (channel "chrome"), so no
 * browser download is needed; run `npx playwright install chromium` and drop
 * the channel to use Playwright's own build instead.
 *
 * Two projects:
 *  - "smoke" runs against `next start` on port 3110 with no engine configured
 *    (demo mode, and live mode through the unconfigured CLI bridge).
 *  - "control-api" runs against a second `next start` on port 3111 whose
 *    INTELOS_API_URL points at a stub of `intelos api` (e2e/fixtures), so live
 *    mode reads and writes through the control API.
 *
 * Set PLAYWRIGHT_BASE_URL to test a server that is already running (smoke
 * project). Set PLAYWRIGHT_API_BASE_URL as well, to a Studio whose
 * INTELOS_API_URL points at the stub, to include the control-api project.
 */
const external = process.env.PLAYWRIGHT_BASE_URL;
const externalApi = process.env.PLAYWRIGHT_API_BASE_URL;
const baseURL = external ?? "http://localhost:3110";
const apiBaseURL = externalApi ?? "http://localhost:3111";
const runApiProject = !external || Boolean(externalApi);

export default defineConfig({
  testDir: "e2e",
  timeout: 60_000,
  fullyParallel: true,
  reporter: [["list"]],
  use: { channel: "chrome", trace: "retain-on-failure" },
  projects: [
    { name: "smoke", testIgnore: /control-api\.spec\.ts/, use: { baseURL } },
    ...(runApiProject ? [{ name: "control-api", testMatch: /control-api\.spec\.ts/, use: { baseURL: apiBaseURL } }] : []),
  ],
  // Started in order: the first builds the app, the others reuse the build.
  webServer: external
    ? undefined
    : [
        { command: "pnpm build && pnpm exec next start --port 3110", url: baseURL, timeout: 300_000, reuseExistingServer: true },
        {
          command: "node e2e/fixtures/control-api-stub.mjs",
          url: `${STUB_URL}/__requests`,
          env: { STUB_PORT: String(STUB_PORT), STUB_TOKEN },
          timeout: 30_000,
          reuseExistingServer: false,
        },
        {
          command: "pnpm exec next start --port 3111",
          url: apiBaseURL,
          env: { INTELOS_API_URL: STUB_URL, INTELOS_API_TOKEN: STUB_TOKEN },
          timeout: 120_000,
          reuseExistingServer: false,
        },
      ],
});
