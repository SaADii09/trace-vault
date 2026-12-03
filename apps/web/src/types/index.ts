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

// ---------------------------------------------------------------------------
// Benchmarks (Rust vs Python proxy overhead)
// ---------------------------------------------------------------------------

export type BenchmarkEngine = "rust" | "python";

export interface BenchmarkPercentiles {
  p50Ms: number;
  p95Ms: number;
  p99Ms: number;
}

export interface BenchmarkResult {
  engine: BenchmarkEngine;
  iterations: number;
  /** Added proxy overhead versus a direct call to the mock upstream. */
  overhead: BenchmarkPercentiles;
  idleRssMb: number;
  loadedRssMb: number;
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
