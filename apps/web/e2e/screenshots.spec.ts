import { mkdirSync } from "node:fs";
import path from "node:path";

import { expect, test } from "@playwright/test";

import { seedTraces } from "./fixtures/seed-traces";

/**
 * Step 7 screenshot pass (board directive msg_46fa8c98): real Playwright
 * screenshots of every TraceVault UI page and key state, captured against
 * the LIVE services (proxy :8080 with the deterministic mock upstream,
 * replay :8000, web dev :3000) — no mocked/fake UI data. Saved as numbered
 * PNGs under docs/screenshots/ and committed to origin/main.
 */

const SHOT_DIR = path.resolve("../../docs/screenshots");

const shot = (name: string) => path.join(SHOT_DIR, name);

test.describe.serial("UI screenshots", () => {
  test.beforeAll(async ({ request }) => {
    mkdirSync(SHOT_DIR, { recursive: true });
    await seedTraces(request);
  });

  test("01 home with the live warm-up banner", async ({ page }) => {
    await page.goto("/");
    // Let the banner resolve both live service statuses first.
    await expect(
      page.getByText(/Proxy:\s*(warm|cold|unreachable)/),
    ).toBeVisible({ timeout: 30_000 });
    await page.waitForTimeout(500);
    await page.screenshot({ path: shot("01-home.png"), fullPage: true });
  });

  test("02 cold-start explainer page", async ({ page }) => {
    await page.goto("/cold-start");
    await expect(
      page.getByRole("heading", { name: /Free-tier cold-start warm-up/ }),
    ).toBeVisible();
    await page.screenshot({ path: shot("02-cold-start-page.png"), fullPage: true });
  });

  test("03 flamegraph with live seeded traces", async ({ page }) => {
    await page.goto("/flamegraph");
    await expect
      .poll(async () => page.locator("table tbody tr").count(), {
        timeout: 30_000,
      })
      .toBeGreaterThanOrEqual(3);
    await page.waitForTimeout(500);
    await page.screenshot({ path: shot("03-flamegraph-live.png"), fullPage: true });
  });

  test("04 flamegraph with a selected trace waterfall", async ({ page }) => {
    await page.goto("/flamegraph");
    const rows = page.locator("table tbody tr");
    await expect
      .poll(async () => rows.count(), { timeout: 30_000 })
      .toBeGreaterThanOrEqual(3);
    await rows.first().getByRole("button").click();
    await expect(
      page.getByRole("button", { name: /policy_scan span/ }),
    ).toBeVisible();
    await page.waitForTimeout(500);
    await page.screenshot({ path: shot("04-flamegraph-selected.png"), fullPage: true });
  });

  test("04b trace detail drawer open on a selected span", async ({
    page,
  }) => {
    await page.goto("/flamegraph");
    const rows = page.locator("table tbody tr");
    await expect
      .poll(async () => rows.count(), { timeout: 30_000 })
      .toBeGreaterThanOrEqual(3);
    await rows.first().getByRole("button").click();
    await page.getByRole("button", { name: /policy_scan span/ }).click();
    const drawer = page.getByRole("dialog");
    await expect(drawer).toBeVisible();
    await expect(drawer.getByText("Span JSON")).toBeVisible();
    await page.waitForTimeout(300);
    await page.screenshot({ path: shot("08-trace-drawer.png"), fullPage: true });
  });

  test("05 flamegraph empty state", async ({ page }) => {
    await page.goto("/flamegraph");
    await expect(
      page.getByRole("heading", { name: "Span waterfall" }),
    ).toBeVisible();
    await expect(page.getByText("No trace selected")).toBeVisible();
    await page.screenshot({ path: shot("05-flamegraph-empty.png"), fullPage: true });
  });

  test("06 policy tester live verdict", async ({ page }) => {
    await page.goto("/policy-tester");
    await expect(page.getByText("3-axum-proxy").first()).toBeVisible({
      timeout: 30_000,
    });
    await page.getByRole("button", { name: "Run test" }).click();
    await expect(page.getByText("DENIED")).toBeVisible({ timeout: 30_000 });
    await expect(
      page
        .getByRole("list")
        .getByText(/sql denylist: sql-drop-table \(DROP TABLE statement\)/),
    ).toBeVisible();
    await page.waitForTimeout(500);
    await page.screenshot({ path: shot("06-policy-verdict.png"), fullPage: true });
  });

  test("07 benchmark page with measured data", async ({ page }) => {
    await page.goto("/benchmark");
    await expect(
      page.getByRole("region", { name: "Rust (axum)" }),
    ).toBeVisible();
    await expect(page.getByRole("region", { name: "Python (FastAPI)" })).toBeVisible();
    await page.waitForTimeout(1000); // recharts settles
    await page.screenshot({ path: shot("07-benchmark.png"), fullPage: true });
  });
});