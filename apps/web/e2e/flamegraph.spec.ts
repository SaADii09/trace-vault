import { expect, test } from "@playwright/test";

import { seedTraces } from "./fixtures/seed-traces";

/**
 * Journey B — flamegraph page: the live trace list loads seeded traces,
 * the tenant filter narrows and clears, and selecting a trace renders the
 * span waterfall with the honest sample-data note.
 */
test.describe("flamegraph page", () => {
  test.beforeAll(async ({ request }) => {
    await seedTraces(request);
  });

  test("lists seeded traces and filters by tenant", async ({ page }) => {
    await page.goto("/flamegraph");

    const rows = page.locator("table tbody tr");
    await expect
      .poll(async () => rows.count(), {
        timeout: 30_000,
        message: "trace list should load the seeded traces",
      })
      .toBeGreaterThanOrEqual(3);

    // Tenant filter narrows to tenant-alpha (chat + mcp = 2 seeded traces).
    await page.getByPlaceholder("Filter by tenant...").fill("tenant-alpha");
    await expect.poll(async () => rows.count(), { timeout: 15_000 }).toBe(2);
    for (const row of await rows.all()) {
      await expect(row).toContainText("tenant-alpha");
    }

    // Clear resets to every seeded trace.
    await page.getByRole("button", { name: "Clear" }).click();
    await expect.poll(async () => rows.count(), { timeout: 15_000 }).toBe(3);
  });

  test("selecting a trace renders the waterfall with the contract note", async ({
    page,
  }) => {
    await page.goto("/flamegraph");

    const rows = page.locator("table tbody tr");
    await expect
      .poll(async () => rows.count(), { timeout: 30_000 })
      .toBeGreaterThanOrEqual(3);

    await rows.first().click();

    await expect(
      page.getByRole("heading", { name: "Span waterfall" }),
    ).toBeVisible();

    // Honest contract note: span detail is sample data (no detail endpoint).
    await expect(
      page.getByText(
        /Span detail shown is sample data: GET \/v1\/traces returns trace summaries/,
      ),
    ).toBeVisible();

    // The sample waterfall renders its spans.
    for (const spanName of [
      "request",
      "policy_scan",
      "upstream_call",
      "budget_reconcile",
    ]) {
      await expect(
        page.getByRole("button", { name: new RegExp(spanName) }).first(),
      ).toBeVisible();
    }
  });
});