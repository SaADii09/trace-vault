import { mkdirSync } from "node:fs";
import path from "node:path";

import { expect, test } from "@playwright/test";

import { seedTraces } from "./fixtures/seed-traces";

/**
 * Stage 3 (Task #23) — the multi-viewport responsive contract.
 *
 * The design exit bar requires 375 / 768 / 1440 to be perfect: ZERO
 * horizontal document overflow. The assertion is the platform-level
 * truth — `document.documentElement.scrollWidth <= window.innerWidth` —
 * not a per-component guess, because a contained scroll (a wide table
 * inside its card) is legal while a page-level scrollbar is not.
 *
 * Captures one fullPage PNG per route per viewport into
 * docs/screenshots/after/ so vision-qa's Roast Pass #2 scores every
 * viewport from real evidence. Runs against the live dev.sh stack
 * started by playwright.config.ts (proxy 8080 / replay 8000 / web 3000).
 */

const SHOT_DIR = path.resolve("../../docs/screenshots/after");

const VIEWPORTS = [
  { name: "desktop-1440", width: 1440, height: 900 },
  { name: "tablet-768", width: 768, height: 1024 },
  { name: "mobile-375", width: 375, height: 812 },
];

const ROUTES = [
  { route: "/", file: "home" },
  { route: "/flamegraph", file: "flamegraph" },
  { route: "/policy-tester", file: "policy-tester" },
  { route: "/benchmark", file: "benchmark" },
  { route: "/cold-start", file: "cold-start" },
];

const shot = (name: string) => path.join(SHOT_DIR, name);

test.describe.serial("responsive overflow contract (Stage 3)", () => {
  test.beforeAll(async ({ request }) => {
    mkdirSync(SHOT_DIR, { recursive: true });
    await seedTraces(request);
  });

  for (const vp of VIEWPORTS) {
    test(`${vp.name}: zero horizontal overflow on every route`, async ({
      page,
    }) => {
      test.slow(); // five routes × three viewports, real fonts, real data
      await page.setViewportSize({ width: vp.width, height: vp.height });

      for (const { route, file } of ROUTES) {
        await page.goto(route);
        // Fonts settle asynchronously; a fixed trace list polls, so
        // networkidle can lag — give the layout a deterministic beat
        // instead of an arbitrary sleep.
        await page
          .waitForLoadState("networkidle")
          .catch(() => undefined);
        await page.waitForTimeout(300);

        const metrics = await page.evaluate(() => ({
          scrollWidth: document.documentElement.scrollWidth,
          innerWidth: window.innerWidth,
        }));
        expect(
          metrics.scrollWidth,
          `${route} at ${vp.name} must not overflow horizontally (scrollWidth ${metrics.scrollWidth} > innerWidth ${metrics.innerWidth})`,
        ).toBeLessThanOrEqual(metrics.innerWidth);

        await page.screenshot({
          path: shot(`${vp.name}-${file}.png`),
          fullPage: true,
        });
      }
    });
  }

  test("mobile-375: flamegraph selection renders without overflow", async ({
    page,
  }) => {
    // The key interactive state on the smallest viewport: select a trace
    // from the ledger and render the span waterfall (the hero artefact).
    await page.setViewportSize({ width: 375, height: 812 });
    await page.goto("/flamegraph");

    const rows = page.locator("table tbody tr");
    await expect
      .poll(async () => rows.count(), { timeout: 30_000 })
      .toBeGreaterThanOrEqual(3);
    await rows.first().getByRole("button").click();

    await expect(
      page.getByRole("button", { name: /policy_scan span/ }),
    ).toBeVisible();

    const metrics = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
    }));
    expect(metrics.scrollWidth).toBeLessThanOrEqual(metrics.innerWidth);

    await page.screenshot({
      path: shot("mobile-375-flamegraph-selected.png"),
      fullPage: true,
    });

    // The interactive artifact: open the span drawer so Roast Pass
    // scores a real interactive state instead of only static pages.
    await page.getByRole("button", { name: /policy_scan span/ }).click();
    const drawer = page.getByRole("dialog");
    await expect(drawer).toBeVisible();
    await page.waitForTimeout(300);
    await page.screenshot({
      path: shot("mobile-375-trace-drawer.png"),
      fullPage: true,
    });
  });
});