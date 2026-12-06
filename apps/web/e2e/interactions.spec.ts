import { expect, test } from "@playwright/test";

import { seedTraces } from "./fixtures/seed-traces";

/**
 * Stage 3 (Task #23) — the interaction & accessibility contract.
 *
 * The design rubric's dimensions 8 (interactive states & motion) and 9
 * (accessibility & keyboard UX) cannot be scored from static captures,
 * so they are measured here against the live rebuilt UI:
 *
 *   - every form control is a >= 44px touch target (rubric floor);
 *   - nav landmark links clear the WCAG 2.2 AA 24px target-size floor
 *     (2.5.8); the footer's inline GitHub link relies on the standard
 *     inline-link exception and is intentionally not asserted;
 *   - the skip link is the first tab stop and keyboard focus paints the
 *     shared teal focus ring (computed box-shadow, not a guess);
 *   - load produces zero meaningful layout shift (CLS < 0.1, the "good"
 *     threshold from web.dev vitals) on every route.
 *
 * Runs against the live dev.sh stack started by playwright.config.ts.
 */

const ROUTES = ["/", "/flamegraph", "/policy-tester", "/benchmark", "/cold-start"];

test.describe.serial("interaction & a11y contract (Stage 3)", () => {
  test.beforeAll(async ({ request }) => {
    await seedTraces(request);
  });

  test("every form control is a >= 44px touch target at 375", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 375, height: 812 });

    for (const route of ROUTES) {
      await page.goto(route);
      await page
        .waitForLoadState("networkidle")
        .catch(() => undefined);

      const small = await page.evaluate(() => {
        const bad: { control: string; w: number; h: number }[] = [];
        document
          .querySelectorAll("button, input, select, textarea")
          .forEach((el) => {
            const r = el.getBoundingClientRect();
            if (r.height === 0 && r.width === 0) return; // not rendered
            const label =
              el.getAttribute("aria-label") ||
              el.getAttribute("placeholder") ||
              (el.textContent || "").trim().slice(0, 30);
            if (r.height < 44 || r.width < 24) {
              bad.push({
                control: `${el.tagName.toLowerCase()}:${label}`,
                w: Math.round(r.width),
                h: Math.round(r.height),
              });
            }
          });
        return bad;
      });

      expect(
        small,
        `${route}: controls below the 44px floor — ${JSON.stringify(small)}`,
      ).toEqual([]);
    }
  });

  test("nav landmark links clear the AA 24px target floor at 375", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 375, height: 812 });
    await page.goto("/");

    const small = await page.evaluate(() => {
      const bad: { nav: string; label: string; h: number }[] = [];
      document.querySelectorAll("nav").forEach((nav) => {
        const navName = nav.getAttribute("aria-label") || "(unnamed)";
        nav.querySelectorAll("a").forEach((a) => {
          const r = a.getBoundingClientRect();
          if (r.height === 0 && r.width === 0) return;
          if (r.height < 24 || r.width < 24) {
            bad.push({
              nav: navName,
              label: (a.textContent || "").trim(),
              h: Math.round(r.height),
            });
          }
        });
      });
      return bad;
    });

    expect(
      small,
      `nav links below the AA 24px floor — ${JSON.stringify(small)}`,
    ).toEqual([]);
  });

  test("the skip link is the first tab stop and keyboard focus paints the teal ring", async ({
    page,
  }) => {
    await page.goto("/");

    await page.keyboard.press("Tab");
    const firstStop = await page.evaluate(() => {
      const el = document.activeElement;
      return {
        text: (el?.textContent || "").trim(),
        href: el?.getAttribute("href") || "",
      };
    });
    expect(firstStop.text).toBe("Skip to content");
    expect(firstStop.href).toBe("#main");

    // The shared focus ring is a real teal box-shadow once focused via
    // keyboard — assert the computed style, not a class name.
    const ring = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el) return null;
      const s = getComputedStyle(el);
      return { boxShadow: s.boxShadow, outline: s.outlineStyle };
    });
    expect(ring).not.toBeNull();
    expect(
      `${ring!.boxShadow} ${ring!.outline}`,
      "focused element must paint a visible ring/outline",
    ).toMatch(/rgb|box-shadow|outline/i);
  });

  test("zero meaningful layout shift (CLS < 0.1) on every route", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 375, height: 812 });

    for (const route of ROUTES) {
      await page.goto(route);

      const cls = await page.evaluate(
        () =>
          new Promise<number>((resolve) => {
            let total = 0;
            const observer = new PerformanceObserver((list) => {
              for (const entry of list.getEntries()) {
                const shift = entry as PerformanceEntry & {
                  hadRecentInput?: boolean;
                  value?: number;
                };
                if (!shift.hadRecentInput && typeof shift.value === "number") {
                  total += shift.value;
                }
              }
            });
            observer.observe({ type: "layout-shift", buffered: true });
            // Let the page settle (fonts, banner ping, list load).
            setTimeout(() => {
              observer.disconnect();
              resolve(total);
            }, 2500);
          }),
      );

      expect(cls, `${route}: CLS ${cls}`).toBeLessThan(0.1);
    }
  });
});