import { expect, test } from "@playwright/test";

/**
 * Journey C — policy tester: asserts against the REAL live policy engine.
 *
 * Verified mechanics (services/proxy-rs): the payload is the serialized
 * JSON-RPC params; `looks_like_sql` matches the sample's SELECT/DROP text;
 * the first matching SQL denylist rule is `sql-drop-table`, so the default
 * sample (web_search with "SELECT * FROM users; DROP TABLE sessions;--")
 * must be DENIED with reason "sql denylist: sql-drop-table (DROP TABLE
 * statement)" and JSON-RPC error code -32603.
 */
test.describe("policy tester", () => {
  test("shows the introspection and denies the default sample tool call", async ({
    page,
  }) => {
    await page.goto("/policy-tester");

    // Introspection card loads from the live proxy.
    await expect(page.getByText("3-axum-proxy").first()).toBeVisible({
      timeout: 30_000,
    });
    await expect(page.getByText(/Denylist rules/)).toBeVisible();

    // The default params are prefilled with the SQL-shaped payload.
    const params = page.getByRole("textbox", { name: "Params (JSON)" });
    await expect(params).toContainText("DROP TABLE");

    await page.getByRole("button", { name: "Run test" }).click();

    // The verdict comes from the live policy engine, not a stub.
    await expect(page.getByText("DENIED")).toBeVisible({ timeout: 30_000 });
    // The reason also appears inside the raw-response <details>; assert on
    // the reasons list specifically.
    await expect(
      page
        .getByRole("list")
        .getByText(/sql denylist: sql-drop-table \(DROP TABLE statement\)/),
    ).toBeVisible();

    // The correlated trace id links back to the flamegraph page.
    await expect(page.getByText(/Correlated trace id:/)).toBeVisible();

    // The raw response carries the real JSON-RPC error code.
    await page.getByText("Raw JSON-RPC response").click();
    await expect(page.getByText(/"code":\s*-32603/)).toBeVisible();
  });
});