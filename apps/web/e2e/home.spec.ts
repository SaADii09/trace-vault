import { expect, test } from "@playwright/test";

/**
 * Journey A — home page renders and the primary navigation works.
 */
test.describe("home page", () => {
  test("renders the shell, nav, and footer", async ({ page }) => {
    await page.goto("/");

    await expect(page).toHaveTitle(/TraceVault/);

    const nav = page.getByRole("navigation", { name: "Main navigation" });
    for (const label of [
      "Home",
      "Flamegraph",
      "Policy Tester",
      "Benchmark",
      "Cold-Start",
    ]) {
      await expect(nav.getByRole("link", { name: label })).toBeVisible();
    }

    await expect(
      page.getByText(/Rust policy proxy, Python trajectory replay/),
    ).toBeVisible();
  });

  test("every nav link reaches its route with a real heading", async ({
    page,
  }) => {
    const routes: { link: string; path: string; heading: RegExp }[] = [
      {
        link: "Flamegraph",
        path: "/flamegraph",
        heading: /Trace Flamegraph Timeline/,
      },
      {
        link: "Policy Tester",
        path: "/policy-tester",
        heading: /Policy Rule Tester/,
      },
      {
        link: "Benchmark",
        path: "/benchmark",
        heading: /Rust vs Python Proxy Overhead/,
      },
      {
        link: "Cold-Start",
        path: "/cold-start",
        heading: /Free-Tier Cold-Start Warm-Up/,
      },
    ];

    await page.goto("/");
    for (const route of routes) {
      await page
        .getByRole("navigation", { name: "Main navigation" })
        .getByRole("link", { name: route.link })
        .click();
      await expect(page).toHaveURL(new RegExp(`${route.path}$`));
      await expect(page.getByRole("heading", { level: 1 })).toHaveText(
        route.heading,
      );
    }
  });
});