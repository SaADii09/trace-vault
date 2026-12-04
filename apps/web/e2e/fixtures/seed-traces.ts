import { expect, type APIRequestContext } from "@playwright/test";

/**
 * Deterministic trace seeding for the flamegraph E2E journey.
 *
 * Runs in the Node test process (no browser/CORS) against the Rust proxy
 * directly. With CHRONOS_MOCK_UPSTREAM=true the upstream responses are
 * deterministic (fixed seed), and the default trace store is in-memory, so
 * each fresh server start yields exactly the traces seeded here.
 */

const PROXY_BASE_URL = process.env.E2E_PROXY_URL ?? "http://localhost:8080";

const TENANT_HEADER = "x-tracevault-tenant";

async function waitForProxy(request: APIRequestContext): Promise<void> {
  const deadline = Date.now() + 60_000;
  let lastError: unknown = null;
  while (Date.now() < deadline) {
    try {
      const response = await request.get(`${PROXY_BASE_URL}/health`);
      if (response.ok()) return;
      lastError = new Error(`health status ${response.status()}`);
    } catch (error) {
      lastError = error;
    }
    await new Promise((resolve) => setTimeout(resolve, 1000));
  }
  throw new Error(`proxy never became healthy: ${String(lastError)}`);
}

/** Seed three traces: two chat completions (tenants alpha/beta) and one
 * allowed MCP tool call (tenant alpha). */
export async function seedTraces(
  request: APIRequestContext,
): Promise<void> {
  await waitForProxy(request);

  const chatAlpha = await request.post(
    `${PROXY_BASE_URL}/v1/chat/completions`,
    {
      headers: { [TENANT_HEADER]: "tenant-alpha" },
      data: {
        model: "gpt-4o-mini",
        messages: [{ role: "user", content: "hello from e2e" }],
      },
    },
  );
  expect(chatAlpha.status(), "chat completion (alpha) must succeed").toBe(200);

  const chatBeta = await request.post(
    `${PROXY_BASE_URL}/v1/chat/completions`,
    {
      headers: { [TENANT_HEADER]: "tenant-beta" },
      data: {
        model: "gpt-4o-mini",
        messages: [{ role: "user", content: "world from e2e" }],
      },
    },
  );
  expect(chatBeta.status(), "chat completion (beta) must succeed").toBe(200);

  // Allowed tool call: nothing denylisted in these arguments.
  const mcpAllowed = await request.post(`${PROXY_BASE_URL}/v1/mcp/intercept`, {
    headers: { [TENANT_HEADER]: "tenant-alpha" },
    data: {
      jsonrpc: "2.0",
      id: 1,
      method: "tools/call",
      params: {
        name: "web_search",
        arguments: { query: "axum middleware ordering" },
      },
    },
  });
  expect(mcpAllowed.status(), "mcp intercept must answer 200").toBe(200);
  const body = (await mcpAllowed.json()) as {
    result?: { policy_decision?: string } | null;
    error?: unknown;
  };
  expect(
    body.result?.policy_decision,
    "the seeded tool call must be allowed by the live policy engine",
  ).toBe("allow");
}