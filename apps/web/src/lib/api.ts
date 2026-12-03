/**
 * Typed fetch wrappers for the TraceVault backend services.
 *
 * - Rust proxy (services/proxy-rs): /health, /v1/traces, /v1/policies
 * - Python replay (services/replay-py): /health, /replay/run, /replay/diff
 *
 * Base URLs come from NEXT_PUBLIC_* environment variables (see .env.example).
 */
import type {
  Policy,
  PolicyTestRequest,
  ReplayDiffResult,
  ReplayRunRequest,
  ReplayRunResult,
  RuleTestResult,
  ServiceHealth,
  Trace,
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

export async function fetchTrace(traceId: string): Promise<Trace> {
  return requestJson<Trace>(
    PROXY_BASE_URL,
    `/v1/traces/${encodeURIComponent(traceId)}`,
  );
}

export async function fetchPolicies(tenantId?: string): Promise<Policy[]> {
  return requestJson<Policy[]>(
    PROXY_BASE_URL,
    `/v1/policies${tenantQuery(tenantId)}`,
  );
}

export async function testPolicyRule(
  payload: PolicyTestRequest,
): Promise<RuleTestResult> {
  return requestJson<RuleTestResult>(PROXY_BASE_URL, "/v1/policies/test", {
    method: "POST",
    body: JSON.stringify(payload),
  });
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
