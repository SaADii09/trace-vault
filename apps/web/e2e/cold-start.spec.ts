import { expect, test } from "@playwright/test";

/**
 * Journey E — the global free-tier warm-up banner: renders, pings on
 * demand, and dismisses per session.
 *
 * A slow-but-alive service legitimately reports "cold" (the banner's own
 * threshold), so any of warm/cold/unreachable is an acceptable resolved
 * state; what must hold is that the banner resolves and stays operable.
 */
test.describe("cold-start warm-up banner", () => {
  test("renders and resolves both service statuses", async ({ page }) => {
    await page.goto("/");

    const banner = page.getByRole("status").filter({
      hasText: "Free-tier warm-up",
    });
    await expect(banner).toBeVisible();

    // Initial "checking" resolves to a real status for both services.
    await expect(
      banner.getByText(/Proxy:\s*(warm|cold|unreachable)/),
    ).toBeVisible({ timeout: 30_000 });
    await expect(
      banner.getByText(/Replay:\s*(warm|cold|unreachable)/),
    ).toBeVisible({ timeout: 30_000 });

    // The first completed check stamps a last-ping time.
    await expect(banner.getByText(/Last ping/)).toBeVisible();
  });

  test("ping now re-checks immediately", async ({ page }) => {
    await page.goto("/");
    const banner = page.getByRole("status").filter({
      hasText: "Free-tier warm-up",
    });
    await expect(
      banner.getByText(/Proxy:\s*(warm|cold|unreachable)/),
    ).toBeVisible({ timeout: 30_000 });

    const lastPing = banner.getByText(/Last ping/);
    await expect(lastPing).toBeVisible();
    const before = await banner.innerText();

    await banner.getByRole("button", { name: "Ping now" }).click();

    // The re-check restamps the banner (last-ping timestamp and/or the
    // per-service latency readout both change on a fresh probe), so poll
    // the banner's whole text rather than one second-precision stamp.
    await expect
      .poll(async () => (await banner.innerText()) !== before, {
        timeout: 20_000,
        message: "banner text should update after a manual ping",
      })
      .toBe(true);
  });

  test("dismiss hides the banner for the session and a fresh context sees it again", async ({
    page,
    browser,
  }) => {
    await page.goto("/");
    const banner = page.getByRole("status").filter({
      hasText: "Free-tier warm-up",
    });
    await expect(banner).toBeVisible();

    await banner.getByRole("button", { name: "Dismiss" }).click();
    await expect(banner).toBeHidden();

    // Still hidden after client-side navigation (sessionStorage persists).
    // Scope to the surface nav: the home page also links to the benchmark
    // page from its ledger index. The generous URL timeout covers the dev
    // server's on-demand route compile (the benchmark route pulls in a
    // 1233-line JSON artifact + recharts), which can outlast a default
    // 5s window when this test is the first to visit the route.
    await page
      .getByRole("navigation", { name: "TraceVault surfaces" })
      .getByRole("link", { name: "Benchmark" })
      .click();
    await expect(page).toHaveURL(/\/benchmark$/, { timeout: 30_000 });
    await expect(
      page.getByRole("status").filter({ hasText: "Free-tier warm-up" }),
    ).toBeHidden();

    // A fresh browser context (new sessionStorage) shows it again.
    const freshContext = await browser.newContext();
    const freshPage = await freshContext.newPage();
    await freshPage.goto("/");
    await expect(
      freshPage.getByRole("status").filter({ hasText: "Free-tier warm-up" }),
    ).toBeVisible();
    await freshContext.close();
  });
});