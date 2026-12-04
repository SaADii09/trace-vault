import { expect, test } from "@playwright/test";

import results from "../../../benchmarks/results.json";

/**
 * Journey D — benchmark page renders the committed Step 4 measurements.
 * Expected values are read from the same committed artifact the page
 * imports, so the assertions hold as long as page and data stay in sync.
 */
test.describe("benchmark page", () => {
  test("metric cards, chart, and RSS table render the measured data", async ({
    page,
  }) => {
    await page.goto("/benchmark");

    const rust = results.results.rust.by_qps[50];
    const python = results.results.python.by_qps[50];
    const fmt = (micros: number) => `${(micros / 1000).toFixed(2)} ms`;

    await expect(page.getByText("Rust p50 overhead")).toBeVisible();
    await expect(page.getByText(fmt(rust.overhead_us.p50_us))).toBeVisible();
    await expect(page.getByText(fmt(rust.overhead_us.p99_us))).toBeVisible();
    await expect(page.getByText(fmt(python.overhead_us.p50_us))).toBeVisible();
    await expect(page.getByText(fmt(python.overhead_us.p99_us))).toBeVisible();

    // Chart with the percentile selector renders.
    const selector = page.getByRole("combobox", { name: "Percentile" });
    await expect(selector).toBeVisible();
    await expect(selector).toHaveValue("p50");
    await expect(
      page.getByText(/Proxy-added latency \(ms, lower is better\)/),
    ).toBeVisible();

    // RSS table: one row per measured QPS level.
    const rssRows = page
      .locator("table")
      .filter({ hasText: "Rust idle" })
      .locator("tbody tr");
    await expect(rssRows).toHaveCount(results.benchmark_config.qps_levels.length);
    await expect(rssRows.first()).toContainText(
      String(results.benchmark_config.qps_levels[0]),
    );

    // Raw artifact link points at the committed file on GitHub.
    await expect(
      page.getByRole("link", { name: "benchmarks/results.json" }),
    ).toHaveAttribute(
      "href",
      "https://github.com/SaADii09/trace-vault/blob/main/benchmarks/results.json",
    );
  });
});