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

    // The in-memory proxy store accumulates traces across runs, so assert
    // the filter CONTRACT, not absolute counts: every visible row belongs
    // to the filtered tenant, and the other seeded tenant disappears.
    await page.getByPlaceholder("Filter by tenant…").fill("tenant-alpha");
    await expect
      .poll(
        async () => {
          const texts = await rows.allInnerTexts();
          return (
            texts.length > 0 &&
            texts.every((text) => text.includes("tenant-alpha"))
          );
        },
        { timeout: 15_000, message: "all visible rows must be tenant-alpha" },
      )
      .toBe(true);
    const filtered = await rows.count();
    expect(filtered).toBeLessThanOrEqual(20); // one page
    await expect(page.getByText("tenant-beta")).toBeHidden();

    // Clear restores the unfiltered listing. The floor is the seeded count
    // (3 traces): the in-memory store accumulates across runs on a
    // long-lived server, but a fresh server has exactly the seeds, so
    // assert the stable contract, not the accumulated page size.
    await page.getByRole("button", { name: "Clear" }).click();
    await expect(page.getByPlaceholder("Filter by tenant…")).toHaveValue("");
    await expect
      .poll(async () => rows.count(), { timeout: 15_000 })
      .toBeGreaterThanOrEqual(3);
  });

  test("selecting a trace renders the waterfall with the contract note", async ({
    page,
  }) => {
    await page.goto("/flamegraph");

    const rows = page.locator("table tbody tr");
    await expect
      .poll(async () => rows.count(), { timeout: 30_000 })
      .toBeGreaterThanOrEqual(3);

    // Selection is the row's id button (a real keyboard-operable control).
    await rows.first().getByRole("button").click();

    await expect(
      page.getByRole("heading", { name: "Span waterfall" }),
    ).toBeVisible();

    // Honest contract note, filed as a quiet provenance footnote: span
    // detail is sample data (no detail endpoint).
    await expect(
      page.getByText(
        /Provenance: span detail is sample data — GET \/v1\/traces returns trace summaries/,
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