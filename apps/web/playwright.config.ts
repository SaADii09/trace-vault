import { defineConfig, devices } from "@playwright/test";

/**
 * TraceVault E2E configuration (Step 7).
 *
 * One webServer entry starts all three services through scripts/dev.sh
 * (proxy :8080 with the mock upstream, replay :8000, web dev :3000) and
 * waits for the web server. The browser stays on the Next.js origin:
 * dev-only rewrites in next.config.js forward /api/proxy/* and
 * /api/replay/* to the services, so the inlined NEXT_PUBLIC_* URLs below
 * point at those same-origin paths (the services set no CORS headers).
 */
export default defineConfig({
  testDir: "./e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  workers: process.env.CI ? 1 : undefined,
  reporter: [["html", { outputFolder: "playwright-report" }], ["list"]],
  use: {
    baseURL: "http://localhost:3000",
    trace: "on-first-retry",
    // Video recording is off: it needs Playwright's ffmpeg build, and this
    // environment's browser-registry downloads keep stalling mid-extraction
    // (the system Chrome channel is used instead). Traces and screenshots
    // carry the debugging signal without it.
    video: "off",
    screenshot: "only-on-failure",
    headless: true,
    actionTimeout: 15_000,
    navigationTimeout: 30_000,
  },
  projects: [
    {
      name: "chromium",
      // Drives the machine's installed Google Chrome (channel: "chrome")
      // instead of a downloaded Playwright chromium build: this
      // environment's Playwright browser downloads kept stalling
      // mid-extraction, and the installed stable Chrome is newer and
      // already present. No extra dependency required.
      // scripts/e2e.sh guards this choice (shared-cache rules): it
      // proves the driver exists before the run, and
      // TV_E2E_CHANNEL=chromium switches to the bundled revision
      // (chromium-1255, present in the shared cache — the pin was bumped
      // from 1.48.0/chromium-1140, which never resolved here, during the
      // Task #23 Stage-1 blocking fix).
      use: {
        ...devices["Desktop Chrome"],
        channel: (process.env.TV_E2E_CHANNEL as "chrome" | "chromium") || "chrome",
      },
    },
  ],
  webServer: [
    {
      command: "bash ../../scripts/dev.sh",
      // cwd defaults to this config's directory (apps/web), so the
      // ../../scripts/dev.sh path resolves to the repo-root script.
      url: "http://localhost:3000",
      timeout: 180_000,
      reuseExistingServer: !process.env.CI,
      env: {
        CHRONOS_MOCK_UPSTREAM: "true",
        PROXY_PORT: "8080",
        REPLAY_PORT: "8000",
        WEB_PORT: "3000",
        PORT: "3000",
        RUST_LOG: "warn",
        NEXT_PUBLIC_PROXY_URL: "http://localhost:3000/api/proxy",
        NEXT_PUBLIC_REPLAY_URL: "http://localhost:3000/api/replay",
      },
    },
  ],
  expect: {
    toHaveScreenshot: { maxDiffPixels: 100 },
  },
});