# TraceVault Step 3 Implementation Plan — Axum Proxy, Trace Store & Mock Upstream

## Executive Summary

**Step 3 Goal:** Ship the five public endpoints with real persistence (SQLite/Neon + in-memory/Upstash fallbacks), a production-ready deterministic mock upstream, and integration tests — all while keeping the existing 44 tests (36 unit + 8 integration) passing.

**Scope:**
- `GET /health` — implemented; step bump to `"3-axum-proxy"`
- `POST /v1/chat/completions` — OpenAI-compatible; redaction + budget + trace + mock/live forward
- `POST /v1/mcp/intercept` — JSON-RPC 2.0 tool-call policy intercept; trace enhancements
- `GET /v1/traces` — list with tenant filter, limit, pagination cursor
- `GET /v1/policies` — introspection; step bump + trace_store info

**Work mode:** Single main folder on `main` branch — NO worktree (sequential feature work, AGENTS.md hard rule).

---

## 1. Endpoint Contracts

### 1.1 Common Conventions
- **Tenant header:** `x-tracevault-tenant` (string, optional; defaults to `"local"`)
- **Error envelope:** `{ "error": { "type": "string", "message": "string", ...extra_fields } }`
- **Status codes:** 200 success, 400 bad request, 429 budget exceeded, 500 internal, 501 not implemented (live upstream when mock disabled), 503 store unavailable
- **Content-Type:** application/json

### 1.2 `GET /health`
Response 200: `{ "status": "ok", "service": "trace-vault-proxy", "mock_upstream": true, "step": "3-axum-proxy", "trace_store": "sqlite|in_memory|upstash", "version": "0.1.0" }`. Exercises AppState construction + TraceStore type detection.

### 1.3 `POST /v1/chat/completions`
Request (subset of OpenAI schema): `{ "model": "string (required)", "messages": [{ "role": "system|user|assistant|tool", "content": "string" }], "temperature": "number (optional)", "max_tokens": "integer (optional)", "stream": "boolean (optional, default false — streaming later)" }`

Response 200 (OpenAI chat.completion + TraceVault metadata):
```json
{
  "id": "chatcmpl-...", "object": "chat.completion", "created": 1733241600, "model": "gpt-4o",
  "choices": [{ "index": 0, "message": { "role": "assistant", "content": "..." }, "finish_reason": "stop" }],
  "usage": { "prompt_tokens": 123, "completion_tokens": 45, "total_tokens": 168 },
  "tracevault": { "tenant": "tenant-a", "model": "gpt-4o", "secret_matches_redacted": 0,
    "prompt_tokens": 123, "completion_tokens": 45, "total_cost_microcents": 123456, "trace_id": "uuid-v4" }
}
```
Response 429: `{ "error": { "type": "budget_exceeded", "tenant": ..., "limit_microcents": ..., "consumed_microcents": ..., "requested_microcents": ..., "message": "per-tenant budget exhausted" } }`
Response 501 (live upstream disabled): `{ "error": { "type": "not_implemented", "message": "live upstream forwarding requires OPENAI_API_KEY; run with CHRONOS_MOCK_UPSTREAM=true" } }`

Step 2 components exercised: SecretScanner::scan, PolicyEngine::evaluate, BudgetTracker::check_and_consume (pre-flight; Step 3 adds post-flight completion-token reconciliation), MockOpenAIUpstream::respond, TraceStore::record (trace_id returned in response).

### 1.4 `POST /v1/mcp/intercept`
Request: `{ "jsonrpc": "2.0", "id": "string|integer|null", "method": "tools/call", "params": { "name": "tool", "arguments": {...} } }`
Allowed: `result: { "policy_decision": "allow", "reasons": [], "trace_id": "uuid" }`
Blocked: `error: { "code": -32603, "message": "tool call blocked by TraceVault policy", "data": { "reasons": [...], "trace_id": "uuid" } }`
Pass-through (non tools/call): `result: { "passed_through": true }`
Step 3 enhancement: trace_id in result/error.data for correlation.

### 1.5 `GET /v1/traces`
Query params: `tenant` (filter), `limit` (default 50, 1–200), `cursor` (uuid — return records older than this). Response 200: `{ "count": 42, "next_cursor": "uuid|null", "traces": [{ "id", "created_at", "tenant", "kind", "summary", "tracevault_meta": {...} }] }`. Exercises TraceStore::query with TraceQuery { tenant, limit, cursor }.

### 1.6 `GET /v1/policies`
Response 200: `{ "step": "3-axum-proxy", "redaction": { "scanner_patterns": 14, "entropy_enabled": true }, "denylist": { "shell_rules": 5, "sql_rules": 4, "tool_call_rules": 4 }, "budget": { "limit_microcents": 1000000, "default_tenant": "local", "default_tenant_consumed_microcents": 0, "models_priced": [...], "note": "..." }, "trace_store": { "backend": "sqlite", "url": "sqlite://traces.db" } }`

---

## 2. TraceStore Evolution

### 2.1 Trait Extension
`TraceQuery` gains `cursor: Option<Uuid>` (exclusive upper bound — composite with created_at, see risks). Trait: `record(&self, record: TraceRecord)`, `query(&self, query: &TraceQuery) -> Vec<TraceRecord>`, plus `health_check(&self) -> Result<(), anyhow::Error>` defaulting Ok. Stores become async (sqlx) — use `#[async_trait]`; async-trait must become a DIRECT dependency in Cargo.toml if not already (report the exact Cargo.toml diff).

### 2.2 InMemoryTraceStore — default for tests
Cursor filtering in query: `.filter(|r| query.cursor.map_or(true, |c| r.id < c))`. Stays swappable via `Arc<dyn TraceStore>` in AppState.

### 2.3 SQLiteTraceStore — real implementation (sqlx)
Manual bootstrap (recommended over sqlx::migrate! — avoids sqlx-cli in CI; single idempotent CREATE IF NOT EXISTS at pool creation; dynamic SQL strings keep sqlx offline mode unnecessary):
```sql
CREATE TABLE IF NOT EXISTS traces (
    id          TEXT PRIMARY KEY,           -- uuid v4 as TEXT
    created_at  TEXT NOT NULL,              -- RFC3339 UTC
    tenant      TEXT NOT NULL,
    kind        TEXT NOT NULL,
    summary     TEXT NOT NULL,
    meta        TEXT                        -- JSON blob for tracevault_meta
);
CREATE INDEX IF NOT EXISTS idx_traces_tenant_created ON traces(tenant, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_traces_created ON traces(created_at DESC);
```
Implementation: `SqlxTraceStore { pool: sqlx::SqlitePool }`, `new(connection_url)` connects + bootstraps, async record/query with binds (cursor + tenant conditions composed).

### 2.4 Neon (Postgres) — runtime alternate via DATABASE_URL
One generic `SqlxTraceStore { pool: sqlx::AnyPool }` handles both dialects (sqlite + postgres):
```toml
sqlx = { version = "0.8", default-features = false, features = ["runtime-tokio-rustls", "sqlite", "postgres", "chrono", "uuid"] }
```
Bootstrap runs dialect-appropriate DDL at pool creation.

### 2.5 Upstash (Redis REST) — optional serverless fallback (behind feature flag)
Not a TraceStore-shaped relational impl — separate `UpstashTraceStore` behind `cfg(feature = "upstash")`: sorted set `traces:{tenant}` (score = unix_ms, member = JSON trace), ZREVRANGEBYSCORE with LIMIT. Add `[features] upstash = []` to Cargo.toml. Optional for Step 3 core — must at minimum COMPILE under `cargo build --features upstash`; live-credential tests are gated/skipped with a clear message.

### 2.6 AppState Trace Store Selection (priority)
1. `DATABASE_URL` set → `SqlxTraceStore` (sqlite or pg)
2. feature `upstash` + `UPSTASH_REDIS_REST_URL`/`UPSTASH_REDIS_REST_TOKEN` → `UpstashTraceStore`
3. default → `InMemoryTraceStore`

---

## 3. Mock Upstream & Live Forward Path

### 3.1 MockOpenAIUpstream — determinism
Stable ids `chatcmpl-mock-{stable_hash(request):016x}`, `created: 0`, usage from payload char lengths (len/4), content echoes last user message with `MOCK-REPLY:` prefix. Step 3 additions: honor OpenAI `seed` param (mix into hash), add `system_fingerprint` (deterministic hash of model+prompt), expose `respond_with_usage(prompt_tokens, completion_tokens)` for tests.

### 3.2 LiveOpenAIUpstream (new module `src/live_upstream.rs`)
reqwest client; `chat_completions(&self, request: &Value)` POSTs `{base_url}/v1/chat/completions` with bearer auth. Wiring: AppState gains `live_upstream: Option<LiveOpenAIUpstream>`; chat_completions handler: mock → mock path; live → forward + reconcile; neither → 501. Env: `OPENAI_API_KEY` (required when CHRONOS_MOCK_UPSTREAM=false), `OPENAI_BASE_URL` (default https://api.openai.com), `CHRONOS_MOCK_UPSTREAM=false` enables live.

### 3.3 Completion-Token Budget Reconciliation
Pre-flight `check_and_consume(tenant, model, estimated_prompt_tokens, 0)` → call upstream → post-flight `check_and_consume(tenant, model, 0, completion_tokens)`. If reconciliation fails: log warning, DO NOT fail the response (user already got the completion); record `budget_overage_microcents` in trace metadata; future requests block until budget extends.

---

## 4. Test Plan

### Existing 8 integration tests must pass unmodified (extended response fields only)
`test_health_endpoint` (now asserts step + trace_store), `test_chat_completions_mock_redaction`, `test_chat_completions_budget_enforcement`, `test_mcp_intercept_tool_call_allowed`, `test_mcp_intercept_tool_call_blocked`, `test_policies_introspection`, `test_traces_recorded`, `test_tenant_isolation_budget`.

### New unit tests (10)
traces.rs: `test_inmemory_trace_store_cursor_pagination` (10 records, limit=3, walk pages), `test_inmemory_trace_store_tenant_filter`, `test_sqlite_trace_store_bootstrap` (`sqlite::memory:` creates table+indexes), `test_sqlite_trace_store_record_and_query` (round-trip with tracevault_meta JSON), `test_sqlite_trace_store_concurrent_writes` (100 parallel records)
mock_upstream.rs: `test_mock_deterministic_id` (same request ×10 → same id), `test_mock_seed_variation`, `test_mock_system_fingerprint`
budget.rs: `test_reconcile_completion_tokens_within_limit`, `test_reconcile_completion_tokens_overage_logged`

### New integration tests (9)
`test_chat_completions_reconciliation_success`, `test_chat_completions_reconciliation_overage` (200 + overage in trace), `test_chat_completions_live_upstream_501`, `test_traces_pagination_cursor` (15 records, limit=5, 3 pages), `test_traces_tenant_filter`, `test_traces_tracevault_meta_populated`, `test_mcp_intercept_includes_trace_id`, `test_health_shows_trace_store_backend` (DATABASE_URL=sqlite::memory: → "sqlite"), `test_policies_includes_trace_store_info`

### Totals after Step 3: unit 36+10=46, integration 8+9=17, grand total 63.

---

## 5. Verification Commands (run in services/proxy-rs)

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo test --lib        # 46 unit tests
cargo test --tests      # 17 integration tests
cargo test              # all
cargo build --release
cargo build --features upstash   # feature must compile
```
SQLite in tests: `sqlite::memory:` (no file/cleanup). No sqlx offline mode needed (runtime connection + dynamic SQL).

---

## 6. Risks & Edge Cases

| Risk | Mitigation |
|------|------------|
| sqlx sqlite bundled vs system lib | `sqlx` sqlite feature uses vendored libsqlite3-sys — works on Windows out of the box |
| Neon TLS via rustls | runtime-tokio-rustls already pinned — no OpenSSL |
| Upstash REST vs redis protocol | Upstash REST is HTTP — works edge/serverless |
| Unbounded in-memory trace growth | in-memory only for tests; production backends have indexes; retention_days config later |
| Concurrent SQLite writes | sqlx pool default max 5, WAL default in sqlx 0.8 |
| Error mapping (upstream → proxy) | reqwest::Error → 502; upstream 429 → 429 rate_limited; 401 → 401 |
| UUID v4 cursor ordering randomness | composite cursor: base64(created_at_ms | id), decode for query — id-only `<` is not chronological |
| Budget reconciliation race | per-request handler flow + Mutex serializes; distributed Redis INCRBY Lua later |
| CHRONOS_MOCK_UPSTREAM=false without credentials | 501 with clear message — never panic |

---

## 7. Commit Split (small, independently verified; gate after each)

| Commit | Scope | Message | Verification |
|--------|-------|---------|--------------|
| C1 | traces.rs trait + TraceRecord extension + InMemory cursor | `feat(traces): TraceQuery cursor pagination; TraceRecord.tracevault_meta; InMemory cursor filter` | `cargo test traces` |
| C2 | traces.rs SqlxTraceStore (AnyPool sqlite+pg bootstrap) | `feat(traces): SqlxTraceStore with sqlite/pg bootstrap; manual DDL; AnyPool dialect detection` | `DATABASE_URL=sqlite::memory: cargo test traces` |
| C3 | traces.rs UpstashTraceStore behind feature flag | `feat(traces): UpstashTraceStore (REST sorted set) behind feature flag` | `cargo build --features upstash` |
| C4 | lib.rs AppState::new_from_env store selection | `feat(proxy): runtime trace store selection (DATABASE_URL > UPSTASH > in-memory)` | `cargo test --lib` |
| C5 | mock_upstream.rs seed + system_fingerprint + helpers | `feat(mock): OpenAI seed support + system_fingerprint; test helpers` | `cargo test mock_upstream` |
| C6 | live_upstream.rs + wiring | `feat(proxy): LiveOpenAIUpstream with reqwest; CHRONOS_MOCK_UPSTREAM=false path` | `cargo test --lib` |
| C7 | lib.rs reconciliation + trace_id in responses | `feat(proxy): completion-token budget reconciliation; trace_id in chat/mcp responses` | `cargo test --lib` |
| C8 | lib.rs /health + /v1/policies step bump + store info | `feat(proxy): health/policies report step=3-axum-proxy + trace_store backend` | `cargo test --lib` |
| C9 | lib.rs /v1/traces cursor + tenant filter + meta | `feat(proxy): traces pagination cursor, tenant filter, meta in response` | `cargo test --lib` |
| C10 | tests/integration_test.rs — 9 new tests | `test(integration): reconciliation, pagination, tenant filter, live 501, trace_id, meta, health/policies trace_store` | `cargo test --tests` |
| C11 | Cargo.toml — sqlx postgres, upstash feature, async-trait direct dep (only what is actually needed; report the diff) | `chore(deps): sqlx postgres + upstash feature + async-trait` | `cargo build --release && cargo build --features upstash` |
| C12 | PROGRESS.json, PROGRESS.md — ORCHESTRATOR ONLY (skip) | `chore(progress): Step 3 complete with verification evidence` | full gate |

Cargo.toml changes are allowed ONLY in C11 (or when a compile proves a dep/feature is genuinely required — report exactly what changed and why).

---

## 8. Branch vs Single-Folder — RECOMMENDATION

**Work directly on `main` in the single main folder — NO worktree.** Sequential dependency chain (C1→C12), single writer, hard-rule compliance, fast verification. If parallel work emerges later (Step 4 benchmarks + Step 5 replay-py), worktrees apply then.

---

## 9. File Change Summary (for the coder)

| File | Change |
|------|--------|
| `services/proxy-rs/src/traces.rs` | Major — trait extension, SqlxTraceStore, UpstashTraceStore, InMemory cursor |
| `services/proxy-rs/src/mock_upstream.rs` | Moderate — seed, system_fingerprint, test helpers |
| `services/proxy-rs/src/live_upstream.rs` | New — LiveOpenAIUpstream |
| `services/proxy-rs/src/lib.rs` | Major — AppState::new_from_env, store selection, reconciliation, all 5 handlers enhanced |
| `services/proxy-rs/src/budget.rs` | Minor — reconciliation helper (optional; may stay in lib.rs) |
| `services/proxy-rs/tests/integration_test.rs` | Major — 9 new integration tests |
| `services/proxy-rs/Cargo.toml` | Minor — postgres feature, upstash feature, async-trait direct dep if needed |
| `services/proxy-rs/src/main.rs` | Minor — call AppState::new_from_env().await |

---

**Plan complete.** Persisted by the orchestrator; `coder` executes C1–C11 sequentially in the single main folder on `main`, verification gate after each commit; C12 (progress ledger) is the orchestrator's.