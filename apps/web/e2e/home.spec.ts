import { expect, test } from "@playwright/test";

/**
 * Journey A — home page renders and the primary navigation works.
 */
test.describe("home page", () => {
  test("renders the shell, portfolio frame, nav, and footer", async ({
    page,
  }) => {
    await page.goto("/");

    await expect(page).toHaveTitle(/TraceVault/);

    // Shared portfolio frame (identical across the five fleet apps).
    await expect(
      page.getByRole("link", { name: "SAAD AHMAD" }),
    ).toBeVisible();
    const portfolioNav = page.getByRole("navigation", { name: "Portfolio" });
    for (const label of ["Work", "Resume", "Contact"]) {
      await expect(
        portfolioNav.getByRole("link", { name: label }),
      ).toBeVisible();
    }

    // Bespoke interior: the app's own surfaces.
    const nav = page.getByRole("navigation", { name: "TraceVault surfaces" });
    for (const label of [
      "Home",
      "Flamegraph",
      "Policy Tester",
      "Benchmark",
      "Cold-Start",
    ]) {
      await expect(nav.getByRole("link", { name: label })).toBeVisible();
    }

    // Scoped to the footer landmark: the same positioning phrase also
    // appears in the hero, so an unscoped getByText is ambiguous.
    await expect(
      page
        .getByRole("contentinfo")
        .getByText(
          /deterministic tracing, replay, and policy enforcement for tool-calling LLM agents/i,
        ),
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
        heading: /Rust vs Python proxy overhead/,
      },
      {
        link: "Cold-Start",
        path: "/cold-start",
        heading: /Free-tier cold-start warm-up/,
      },
    ];

    await page.goto("/");
    for (const route of routes) {
      await page
        .getByRole("navigation", { name: "TraceVault surfaces" })
        .getByRole("link", { name: route.link })
        .click();
      await expect(page).toHaveURL(new RegExp(`${route.path}$`), {
        timeout: 30_000,
      });
      await expect(page.getByRole("heading", { level: 1 })).toHaveText(
        route.heading,
      );
    }
  });
});