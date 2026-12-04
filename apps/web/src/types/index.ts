/**
 * Shared TraceVault TypeScript interfaces.
 *
 * These mirror the shapes exposed by the Rust proxy (services/proxy-rs) and the
 * Python replay service (services/replay-py). Token/cost values follow the spec:
 * integers only (u64 micro-cents), transported as strings to avoid JS float drift.
 */

// ---------------------------------------------------------------------------
// Traces (flamegraph)
// ---------------------------------------------------------------------------

export type TraceSpanStatus = "ok" | "error";

export interface TraceSpan {
  /** Unique span id within the trace. */
  id: string;
  /** Parent span id, or null for the root span. */
  parentId: string | null;
  name: string;
  /** Offset from the trace start, in milliseconds. */
  startMs: number;
  durationMs: number;
  status: TraceSpanStatus;
}

export interface TraceToolCall {
  id: string;
  name: string;
  argumentsJson: string;
  resultJson: string | null;
  durationMs: number;
}

/** TraceVault metadata recorded alongside a trace (secret matches, tokens,
 * cost micro-cents, budget overage). All fields are integers (u64) transported
 * as JSON numbers; TypeScript uses `number` which maps from JSON number. */
export interface TraceVaultMeta {
  /** Model that served the request. */
  model: string;
  /** Secret matches redacted out of the request payload. */
  secret_matches_redacted: number;
  /** Prompt tokens charged pre-flight. */
  prompt_tokens: number;
  /** Completion tokens reconciled post-flight. */
  completion_tokens: number;
  /** Total micro-cents charged for the request (integer, never floats). */
  total_cost_microcents: number;
  /** Micro-cents the post-flight reconciliation could not charge because
   * the tenant ceiling was already reached. */
  budget_overage_microcents: number;
}

/** One trace record as recorded by the Rust proxy (the real contract for
 * `GET /v1/traces`). The cursor uses a composite `(created_at_ms, id)` so
 * that pagination is chronological even though span IDs are random UUIDs. */
export interface TraceRecord {
  /** Unique trace id. */
  id: string;
  /** ISO 8601 creation timestamp (the proxy serializes `created_at` with
   * nanosecond precision; see formatCreatedAt for the parsing note). */
  created_at: string;
  /** Tenant that issued the request. */
  tenant: string;
  /** Interaction kind, e.g. "chat.completions" or "mcp.intercept". */
  kind: string;
  /** Short human-readable summary. */
  summary: string;
  /** TraceVault metadata (tokens, cost, secret matches, budget overage). */
  tracevault_meta: TraceVaultMeta;
}

/** Response shape of `GET /v1/traces`: paginated trace listing with cursor. */
export interface TracesListResponse {
  /** Total number of records available (may exceed the page size). */
  count: number;
  /** Opaque pagination cursor for the next page, or null when the last
   * page has been reached. Base64-encoded `created_at_ms|id`. */
  next_cursor: string | null;
  /** Page of trace records newest-first. */
  traces: TraceRecord[];
}

/** Original Trace domain model (kept for compatibility with existing
 * components that reference trace spans and tool calls). */
export interface Trace {
  id: string;
  tenantId: string;
  /** ISO 8601 timestamp. */
  createdAt: string;
  model: string;
  spans: TraceSpan[];
  toolCalls: TraceToolCall[];
  totalDurationMs: number;
}

// ---------------------------------------------------------------------------
// Policies (policy rule tester)
// ---------------------------------------------------------------------------

export type PolicyRuleKind =
  | "secret_redaction"
  | "shell_denylist"
  | "sql_denylist"
  | "token_budget";

export interface PolicyRule {
  id: string;
  kind: PolicyRuleKind;
  enabled: boolean;
  /** Regex pattern, denylist entry, or budget rule expression. */
  pattern: string;
  description: string;
}

export interface Policy {
  id: string;
  tenantId: string;
  version: number;
  /** u64 micro-cents as a string (zero floats, per SPEC). */
  tokenBudgetMicrocents: string;
  rules: PolicyRule[];
}

/** Introspection response shape of `GET /v1/policies` as returned by the
 * Rust proxy. Contains the step tag, redaction scanner stats, denylist rule
 * counts, per-tenant budget status, and the active trace store backend. */
export interface RuleTestResult {
  ruleId: string;
  matched: boolean;
  /** Text after redaction was applied, when the rule matched. */
  redactedText: string | null;
  reason: string;
}

export interface PolicyTestRequest {
  pattern: string;
  sample: string;
}

/** Introspection response shape of `GET /v1/policies` as returned by the
 * Rust proxy. Contains the step tag, redaction scanner stats, denylist rule
 * counts, per-tenant budget status, and the active trace store backend. */
export interface PolicyIntrospection {
  /** Build step tag, always "3-axum-proxy" for this proxy version. */
  step: string;
  /** Redaction scanner configuration. */
  redaction: {
    /** Number of scanner patterns currently loaded. */
    scanner_patterns: number;
    /** Whether entropy detection is enabled. */
    entropy_enabled: boolean;
  };
  /** Denylist rule counts. */
  denylist: {
    /** Shell command denylist rule count. */
    shell_rules: number;
    /** SQL denylist rule count. */
    sql_rules: number;
    /** MCP tool-call denylist rule count. */
    tool_call_rules: number;
  };
  /** Per-tenant budget status. */
  budget: {
    /** Tenant budget ceiling in micro-cents. */
    limit_microcents: number;
    /** Default tenant consumed micro-cents. */
    default_tenant_consumed_microcents: number;
    /** Note about backend state. */
    note: string;
  };
  /** Active trace store backend. */
  trace_store: {
    /** Underlying storage backend. */
    backend: string;
    /** Connection string (sanitized, may be `null` in-memory). */
    url: string | null;
  };
}

// ---------------------------------------------------------------------------
// MCP intercept (policy tester) — real contract of POST /v1/mcp/intercept
// (services/proxy-rs/src/mcp.rs). A JSON-RPC 2.0 response where exactly one
// of result/error is set: allowed tool calls answer
// result {policy_decision: "allow", reasons}, blocked calls answer a
// JSON-RPC error (-32603) with data {reasons}; non-tool methods pass through
// as result {passed_through: true}. The proxy stamps a trace_id into the
// result (or error.data) for correlation with GET /v1/traces.
// ---------------------------------------------------------------------------

/** JSON-RPC request payload sent to the proxy. */
export interface McpInterceptRequest {
  jsonrpc: "2.0";
  id: string | number;
  method: string;
  params?: unknown;
}

/** Structured JSON-RPC error object; `data` carries the policy reasons. */
export interface JsonRpcErrorPayload {
  code: number;
  message: string;
  data?: {
    reasons?: string[];
    trace_id?: string;
    [key: string]: unknown;
  };
}

/** JSON-RPC response payload; `result` carries the policy decision. */
export interface McpInterceptResponse {
  jsonrpc?: "2.0";
  id?: string | number;
  result?: {
    policy_decision?: string;
    reasons?: string[];
    passed_through?: boolean;
    trace_id?: string;
    [key: string]: unknown;
  } | null;
  error?: JsonRpcErrorPayload | null;
}

// ---------------------------------------------------------------------------
// Benchmarks (Rust vs Python proxy overhead)
// ---------------------------------------------------------------------------

/** Original benchmark percentiles type (millisecond values, kept for
 * compatibility with existing components such as BenchmarkChart). */
export type BenchmarkEngine = "rust" | "python";

export interface BenchmarkPercentiles {
  p50Ms: number;
  p95Ms: number;
  p99Ms: number;
}

/** Original BenchmarkResult type (kept for compatibility with existing
 * components). */
export interface BenchmarkResult {
  engine: BenchmarkEngine;
  iterations: number;
  /** Added proxy overhead versus a direct call to the mock upstream. */
  overhead: BenchmarkPercentiles;
  idleRssMb: number;
  loadedRssMb: number;
}

/** New benchmark result types mirroring the real `benchmarks/results.json`
 * file shape (used by C8 static import). */
export interface BenchmarkBaselineDirectMockUs {
  /** Number of failed requests (should be 0 in a clean run). */
  failed_requests: number;
  /** Maximum latency across all samples, in microseconds. */
  max_us: number;
  /** Mean latency across all samples, in microseconds. */
  mean_us: number;
  /** Minimum latency across all samples, in microseconds. */
  min_us: number;
  /** Percentiles (p50, p95, p99) in microseconds. */
  percentiles: {
    p50_us: number;
    p95_us: number;
    p99_us: number;
  };
  /** Number of samples included in the baseline. */
  samples: number;
  /** Standard deviation of latency, in microseconds. */
  stddev_us: number;
}

export interface BenchmarkByQpsRun {
  /** Latency details for a single run. */
  latency: {
    /** Number of failed requests in this run. */
    failed_requests: number;
    /** Maximum latency, in microseconds. */
    max_us: number;
    /** Mean latency, in microseconds. */
    mean_us: number;
    /** Minimum latency, in microseconds. */
    min_us: number;
    /** Percentiles for this run. */
    percentiles: {
      p50_us: number;
      p95_us: number;
      p99_us: number;
    };
    /** Number of samples in this run. */
    samples: number;
    /** Standard deviation, in microseconds. */
    stddev_us: number;
  };
  /** RSS memory, idle, in mebibytes. */
  rss_idle_mb: number;
  /** RSS memory, loaded (median of window), in mebibytes. */
  rss_loaded_mb: number;
  /** Number of RSS samples taken. */
  rss_samples: number;
  /** Run number (1-based). */
  run: number;
}

export interface BenchmarkByQpsQps {
  /** QPS level for this group. */
  qps: number;
  /** Median latency percentiles across all runs at this QPS. */
  median: {
    p50_us: number;
    p95_us: number;
    p99_us: number;
  };
  /** Overhead (proxy-added) percentiles, in microseconds. */
  overhead_us: {
    p50_us: number;
    p95_us: number;
    p99_us: number;
  };
  /** Number of successful runs at this QPS. */
  runs: BenchmarkByQpsRun[];
}

export interface BenchmarkResultsProxy {
  /** Baseline direct-to-mock calls (in-process, no overhead). */
  baseline_direct_mock_us: BenchmarkBaselineDirectMockUs;
  /** Per-QPS breakdown of proxy overhead. */
  by_qps: {
    [qps: number]: BenchmarkByQpsQps;
  };
  /** Proxy identifier. */
  proxy: string;
  /** Measured status label. */
  status: string;
}

/** Full benchmark results shape, mirroring `benchmarks/results.json`. */
export interface BenchmarkResults {
  /** Schema version of this file format. */
  schema_version: string;
  /** UTC timestamp when the benchmark was run. */
  timestamp_utc: string;
  /** Hardware specifications on which the benchmark ran. */
  hardware: {
    /** Number of logical CPU cores. */
    cpu_cores_logical: number;
    /** CPU model string. */
    cpu_model: string;
    /** Operating system identifier. */
    os: string;
    /** Python version string. */
    python_version: string;
    /** Rust version string. */
    rust_version: string;
    /** Total RAM in gigabytes. */
    total_ram_gb: number;
  };
  /** Benchmark configuration that was used. */
  benchmark_config: {
    /** Concurrency strategy description. */
    concurrency: string;
    /** Duration of each measured window, in seconds. */
    duration_seconds: number;
    /** Payload character count per request. */
    payload_chars: number;
    /** Model used for the payload. */
    payload_model: string;
    /** QPS levels that were measured. */
    qps_levels: number[];
    /** RSS sampling interval, in milliseconds. */
    rss_sample_interval_ms: number;
    /** Number of independent runs per QPS/configuration. */
    runs_per_config: number;
    /** Warm-up traffic seconds before the measured window. */
    warmup_seconds: number;
  };
  /** Per-proxy results (rust and python). */
  results: {
    rust: BenchmarkResultsProxy;
    python: BenchmarkResultsProxy;
  };
  /** Human-readable notes about the benchmark run. */
  notes: {
    /** General notes. */
    general: string[];
    /** Python-specific notes. */
    python: string[];
    /** Rust-specific notes. */
    rust: string[];
  };
}

// ---------------------------------------------------------------------------
// Replay (services/replay-py)
// ---------------------------------------------------------------------------

export interface ReplayRunRequest {
  trajectoryId: string;
  /** Candidate policy version, or null to use the latest. */
  policyVersion: number | null;
}

export interface ReplayRunResult {
  trajectoryId: string;
  stepsReplayed: number;
  passed: boolean;
}

export interface ReplayDiffResult {
  trajectoryId: string;
  identical: boolean;
  diffScore: number;
  differences: string[];
}

// ---------------------------------------------------------------------------
// Service health
// ---------------------------------------------------------------------------

export interface ServiceHealth {
  status: string;
}