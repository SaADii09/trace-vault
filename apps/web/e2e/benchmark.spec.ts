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

    // The focal hierarchy groups the metrics per engine (Rust (axum) /
    // Python (FastAPI) sections), so the shared labels ("p50 overhead")
    // are asserted inside their own section — an unscoped locator is
    // ambiguous by design.
    const rustSection = page.getByRole("region", { name: "Rust (axum)" });
    const pythonSection = page.getByRole("region", { name: "Python (FastAPI)" });

    await expect(rustSection.getByText("p50 overhead")).toBeVisible();
    await expect(
      rustSection.getByText(fmt(rust.overhead_us.p50_us)),
    ).toBeVisible();
    await expect(
      rustSection.getByText(fmt(rust.overhead_us.p99_us)),
    ).toBeVisible();
    await expect(pythonSection.getByText("p50 overhead")).toBeVisible();
    await expect(
      pythonSection.getByText(fmt(python.overhead_us.p50_us)),
    ).toBeVisible();
    await expect(
      pythonSection.getByText(fmt(python.overhead_us.p99_us)),
    ).toBeVisible();

    // Chart with the percentile selector renders.
    const selector = page.getByRole("combobox", { name: "Percentile" });
    await expect(selector).toBeVisible();
    await expect(selector).toHaveValue("p50");
    await expect(
      page.getByText(/Proxy-added latency \(ms, lower is better\)/),
    ).toBeVisible();

    // RSS table: engine-grouped ledgers — one group row plus one row per
    // measured QPS level, per engine (so every QPS level appears twice).
    const rssRows = page
      .locator("table")
      .filter({ hasText: "Rust (axum)" })
      .locator("tbody tr");
    await expect(rssRows).toHaveCount(
      results.benchmark_config.qps_levels.length * 2 + 2,
    );
    await expect(rssRows.first()).toContainText("Rust (axum)");
    await expect(
      rssRows.filter({
        hasText: `${results.benchmark_config.qps_levels[0]} QPS`,
      }),
    ).toHaveCount(2);

    // Raw artifact link points at the committed file on GitHub.
    await expect(
      page.getByRole("link", { name: "benchmarks/results.json" }),
    ).toHaveAttribute(
      "href",
      "https://github.com/SaADii09/trace-vault/blob/main/benchmarks/results.json",
    );
  });
});