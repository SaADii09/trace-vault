/**
 * Typed fetch wrappers for the TraceVault backend services.
 *
 * - Rust proxy (services/proxy-rs): /health, /v1/traces, /v1/policies
 * - Python replay (services/replay-py): /health, /replay/run, /replay/diff
 *
 * Base URLs come from NEXT_PUBLIC_* environment variables (see .env.example).
 */
import type {
  McpInterceptResponse,
  PolicyIntrospection,
  ReplayDiffResult,
  ReplayRunRequest,
  ReplayRunResult,
  ServiceHealth,
  Trace,
  TracesListResponse,
} from "@/types";

const PROXY_BASE_URL =
  process.env.NEXT_PUBLIC_PROXY_URL ?? "http://localhost:8080";
const REPLAY_BASE_URL =
  process.env.NEXT_PUBLIC_REPLAY_URL ?? "http://localhost:8000";

/** Error thrown when a backend request returns a non-2xx status. */
export class ApiError extends Error {
  public readonly status: number;

  constructor(status: number, message: string) {
    super(`Request failed with status ${status}: ${message}`);
    this.name = "ApiError";
    this.status = status;
  }
}

async function requestJson<T>(
  baseUrl: string,
  path: string,
  init?: RequestInit,
): Promise<T> {
  const response = await fetch(`${baseUrl}${path}`, {
    ...init,
    headers: {
      "Content-Type": "application/json",
      ...(init?.headers ?? {}),
    },
    cache: "no-store",
  });
  if (!response.ok) {
    const body = await response.text();
    throw new ApiError(response.status, body || response.statusText);
  }
  return (await response.json()) as T;
}

function tenantQuery(tenantId?: string): string {
  return tenantId ? `?tenant_id=${encodeURIComponent(tenantId)}` : "";
}

// ---------------------------------------------------------------------------
// Proxy (Rust, services/proxy-rs)
// ---------------------------------------------------------------------------

export async function fetchProxyHealth(): Promise<ServiceHealth> {
  return requestJson<ServiceHealth>(PROXY_BASE_URL, "/health");
}

export async function fetchTraces(tenantId?: string): Promise<Trace[]> {
  return requestJson<Trace[]>(
    PROXY_BASE_URL,
    `/v1/traces${tenantQuery(tenantId)}`,
  );
}

/** Paginated trace listing against the real `/v1/traces` contract.
 * Accepts an optional tenant filter, cursor, and page limit.
 * Returns the full response shape {count, next_cursor, traces}. */
export async function fetchTracesPaginated(
  tenantId?: string,
  cursor?: string,
  limit?: number,
): Promise<TracesListResponse> {
  const params: Record<string, string> = {};
  if (tenantId) {
    params.tenant = tenantId;
  }
  if (cursor) {
    params.cursor = cursor;
  }
  if (limit) {
    params.limit = String(limit);
  }
  const queryString = new URLSearchParams(params).toString();
  return requestJson<TracesListResponse>(
    PROXY_BASE_URL,
    `/v1/traces?${queryString}`,
  );
}

export async function fetchTrace(traceId: string): Promise<Trace> {
  return requestJson<Trace>(
    PROXY_BASE_URL,
    `/v1/traces/${encodeURIComponent(traceId)}`,
  );
}

export async function fetchPolicies(): Promise<PolicyIntrospection> {
  return requestJson<PolicyIntrospection>(PROXY_BASE_URL, "/v1/policies");
}

/** Test a tool call against the live policy engine.
 *
 * Real contract (services/proxy-rs/src/mcp.rs + lib.rs): POST
 * /v1/mcp/intercept with a JSON-RPC request. The response is either a
 * JSON-RPC result (`policy_decision: "allow"` with reasons, or
 * `passed_through: true` for non-tool methods) or a JSON-RPC error
 * (code -32603, `data.reasons`) when policy blocks the call. The proxy
 * stamps a `trace_id` into the payload either way.
 *
 * Replaces the earlier `testPolicyRule` helper, which targeted a
 * `/v1/policies/test` endpoint that does not exist on the proxy. */
export async function postMcpIntercept(
  request: { method: string; params?: unknown },
  tenant?: string,
): Promise<McpInterceptResponse> {
  return requestJson<McpInterceptResponse>(
    PROXY_BASE_URL,
    "/v1/mcp/intercept",
    {
      method: "POST",
      headers: {
        ...(tenant ? { "x-tracevault-tenant": tenant } : {}),
      },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: `web-${Date.now()}`,
        method: request.method,
        ...(request.params === undefined ? {} : { params: request.params }),
      }),
    },
  );
}

// ---------------------------------------------------------------------------
// Replay (Python, services/replay-py)
// ---------------------------------------------------------------------------

export async function fetchReplayHealth(): Promise<ServiceHealth> {
  return requestJson<ServiceHealth>(REPLAY_BASE_URL, "/health");
}

export async function runReplay(
  payload: ReplayRunRequest,
): Promise<ReplayRunResult> {
  return requestJson<ReplayRunResult>(REPLAY_BASE_URL, "/replay/run", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function diffReplay(
  payload: ReplayRunRequest,
): Promise<ReplayDiffResult> {
  return requestJson<ReplayDiffResult>(REPLAY_BASE_URL, "/replay/diff", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}
