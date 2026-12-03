# TraceVault Step 2 Implementation Plan — Rust Policy Firewall & Budget Guards

## Executive Summary

**Step 2 Goal:** Replace all `unimplemented!()` stubs in the policy engine with production logic:
- **SecretScanner**: Hybrid regex + Shannon entropy detection (API keys `sk-`/Bearer, PEM, `.env`); overlap-safe redaction; evolve `RedactionMatch`/`RedactionReport`
- **PolicyEngine**: Compile denylist patterns to `Regex`, implement `evaluate()` with shell/SQL denylist + tool-call rules keyed on MCP JSON-RPC method names
- **BudgetTracker**: Real cost model from token counts via integer micro-cent math; per-tenant ceilings with safe defaults; overflow safety
- **MCP Intercept**: Wire `intercept()` to `PolicyEngine::evaluate()` with tool-call policy
- **Tests**: ≥12 unit tests + integration tests under `services/proxy-rs/tests/`

All work happens in the **single main folder on `main` branch** — no worktree needed (Step 2 is sequential feature work; hard rule per AGENTS.md).

---

## 1. Module-by-Module Design

### 1.1 `services/proxy-rs/src/redact.rs` — SecretScanner (Regex + Entropy Hybrid)

**Current state:** 3 placeholder patterns (`pem-private-key`, `api-key-bearer`, `env-assignment`); `scan()` returns `RedactionReport` with overlap-safe redaction (`[REDACTED:<pattern_id>]`); no entropy scoring.

**Step 2 design:**

Evolve types (backward-compatible):
- `RedactionMatch { pattern_id, label, start, end, entropy: Option<f64>, match_type: MatchType }` (new fields entropy + match_type)
- `enum MatchType { Regex, Entropy, Hybrid }` (serde snake_case)
- `RedactionReport { matches, redacted }` unchanged except richer matches
- Internal `SecretPattern { id, label, regex: Regex, min_entropy: Option<f64>, entropy_window: usize (default 32) }`

**Pattern catalog (production set):** `pem-private-key`, `pem-certificate`, `api-key-openai` (`sk-[A-Za-z0-9]{16,}`, entropy 3.5), `api-key-anthropic` (`sk-ant-[A-Za-z0-9\-_]{32,}`, 3.5), `api-key-generic` (`(?i)(sk-[A-Za-z0-9]{16,}|Bearer\s+[A-Za-z0-9\-_.]{16,})`, 3.0), `env-assignment` (`(?im)^[A-Z0-9_]*(TOKEN|SECRET|PASSWORD|API_KEY)[A-Z0-9_]*\s*=\s*\S+`, 2.5), `aws-access-key` (`AKIA[0-9A-Z]{16}`), `aws-secret-key` (`[A-Za-z0-9/+=]{40}`, 3.8), `gcp-service-account` (`"type":\s*"service_account"`), `github-token` (`gh[opsu]_[A-Za-z0-9]{36}`, 3.5), `slack-token` (`xox[bpa]-[A-Za-z0-9-]{10,}`, 3.0), `stripe-key` (`sk_(live|test)_[A-Za-z0-9]{24,}`, 3.5), `jwt-token` (`eyJ[A-Za-z0-9-_=]+\.[A-Za-z0-9-_=]+\.[A-Za-z0-9-_=]+`), `private-key-raw` (RSA/EC/OPENSSH PEM variants).

**Shannon entropy — hand-implemented (no new deps):**
```rust
fn shannon_entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() { return 0.0; }
    let mut freq = [0u64; 256];
    for &b in bytes { freq[b as usize] += 1; }
    let len = bytes.len() as f64;
    freq.iter().filter(|&&c| c > 0)
        .map(|&c| { let p = c as f64 / len; -p * p.log2() })
        .sum()
}
```
Compute on the matched slice ± `entropy_window` bytes (clamped to input bounds); skip entropy for `min_entropy = None`.

**Overlap resolution:** matches sorted by `start` then `end` descending (longer wins); skip `start < cursor`; replace shorter on `start == cursor && end > cursor`. `match_type`: `Regex` (regex only), `Hybrid` (regex + entropy), `Entropy` (future). Replacement token stays `[REDACTED:<pattern_id>]`.

### 1.2 `services/proxy-rs/src/policy.rs` — PolicyEngine (Denylist + Tool-Call Rules)

**Current state:** `Denylist` with shell (2 rules) + sql (2 rules); `pattern` is uncompiled `&'static str`; `evaluate()` = `unimplemented!()`; `DenyRule { id, description, pattern }`; `PolicyRequest`/`PolicyDecision` defined but unused.

**Step 2 design:**
- `CompiledDenyRule { id, description, regex: Regex }`; `CompiledDenylist { shell, sql, tool_call }`
- Tool-call denylist rules (keyed on MCP `tools/call` method names): `tool-shell-exec` (tool name contains shell/exec/command; `command` field matches shell denylist), `tool-sql-exec` (sql/query/database; `query`/`statement` field), `tool-file-write-sensitive` (write/file; `path` matches `/etc/`, `/root/`, `~/.ssh/`, `.env`, `id_rsa`), `tool-network-egress` (http/fetch/curl/request; url vs allowlist — future)
- `PolicyEngine::evaluate(&self, request: &PolicyRequest) -> PolicyDecision`:
  1. Secret scan always runs; matches add a reason ("secret redaction: N match(es)") — policy: allow but log (blocking is config-later)
  2. Shell denylist if `looks_like_shell(payload)` — first match sets `allow=false` + reason
  3. SQL denylist if `looks_like_sql(payload)`
  4. Tool-call denylist when `request.tool_name.is_some()` — parse payload JSON, extract `arguments`, rule-specific field match
  5. Budget gate is caller-side (`check_and_consume` after allow); `evaluate()` does not consume
- Helpers: `looks_like_shell(s)` (space + shell verbs rm/curl/wget/bash/sh/python/node/npm/cargo/docker/kubectl/aws/gcloud/terraform), `looks_like_sql(s)` (`(?i)\b(SELECT|INSERT|UPDATE|DELETE|DROP|CREATE|ALTER|TRUNCATE)\b`), `tool_call_matches(rule, tool_name, payload)`
- `describe()` updated: `{"step": "2-policy-engine", "redaction": {"scanner_patterns": 14, "entropy_enabled": true}, "denylist": {"shell_rules": 5, "sql_rules": 4, "tool_call_rules": 4}, "budget": {...}}`

### 1.3 `services/proxy-rs/src/budget.rs` — u64 micro-cents, real cost model

**Current state:** `DEFAULT_TOKEN_BUDGET_MICROCENTS = 1_000_000`; `MICROCENTS_PER_TOKEN_PLACEHOLDER = 1`; `check_and_consume(tenant, estimated_tokens)` with saturating mul + checked_add; `BudgetExceeded { tenant, limit_microcents, consumed_microcents, requested_microcents }`.

**Step 2 design:**
- `MODEL_PRICING: &[(&str, ModelPricing)]` — gpt-4o (250k/1M µ¢ per 1K), gpt-4o-mini (15k/60k), gpt-3.5-turbo (50k/150k), claude-3-5-sonnet (300k/1.5M), claude-3-5-haiku (25k/125k), mock (1/1); `ModelPricing { prompt_microcents_per_1k, completion_microcents_per_1k }`
- `BudgetTracker { limit_microcents, consumed: Mutex<BTreeMap<String,u64>>, tenant_limits: Mutex<BTreeMap<String,u64>>, pricing }`
- `new(limit)`, `set_tenant_limit(tenant, limit)`, `effective_limit(tenant)`
- `compute_cost(model, prompt_tokens, completion_tokens) -> Result<u64, BudgetError>` — unknown model falls back to mock pricing; integer math with checked/saturating ops
- `check_and_consume(tenant_id, model, prompt_tokens, completion_tokens) -> Result<(), BudgetExceeded>` — rejects without consuming on over-limit; overflow → `BudgetExceeded` with `requested_microcents = u64::MAX`
- `estimate_and_consume(tenant_id, model, prompt_chars)` — 4 chars ≈ 1 token heuristic
- Keep the old `check_and_consume(tenant, estimated_tokens)` as a deprecated wrapper → `estimate_and_consume(tenant, "mock", tokens*4)`
- `enum BudgetError { Overflow, ModelNotFound(String) }` + Display + Error impls

### 1.4 `services/proxy-rs/src/mcp.rs` — intercept wired to PolicyEngine

`intercept(request: &JsonRpcRequest, policy: &PolicyEngine, tenant: &str) -> anyhow::Result<JsonRpcResponse>`: non-`tools/call` methods pass through (`result: {"passed_through": true}`); extract tool name from `params.name`; build `PolicyRequest { tenant, tool_name, payload }`; allow → `result: {"policy_decision": "allow", reasons}`; block → JSON-RPC error `-32603` with `data: {reasons}`. main.rs `mcp_intercept` reads `x-tracevault-tenant` header (default tenant) and calls it, mapping errors to 500.

### 1.5 `services/proxy-rs/src/main.rs` — wire real budget

In `chat_completions`: extract `model` (default `"mock"`); estimate prompt tokens from messages (count_message_tokens); `state.policy.budget().check_and_consume(&tenant, model, prompt_tokens, 0)` → on error return the 429 budget_exceeded response; after the mock response optionally reconcile completion tokens (full reconciliation is Step 3 with a live upstream).

### 1.6 Cargo.toml — NO new dependencies

regex, serde, serde_json, anyhow, std::sync::Mutex all already present. Entropy hand-implemented.

---

## 2. Exact Test List (≥12 unit + integration)

### redact.rs (inline #[cfg(test)])
`test_pem_private_key_redaction` (1 match, `[REDACTED:pem-private-key]`), `test_openai_api_key_entropy` (1 match, entropy ≥ 3.5, Hybrid), `test_anthropic_api_key`, `test_env_assignment_redaction` (2 matches, order preserved), `test_aws_keys` (access key no entropy + secret key entropy ≥ 3.8), `test_github_pat`, `test_jwt_token_structural`, `test_overlap_resolution_longer_wins`, `test_crlf_and_unicode` (NBSP + CRLF), `test_entropy_false_positive_code` (low-entropy code string → no match), `test_redaction_report_order` (sorted by start, redacted string correct), `test_empty_and_no_match` (empty + "hello world").

### policy.rs (inline)
`test_shell_denylist_rm_rf` (allow=false, "Recursive force delete"), `test_shell_denylist_curl_pipe_sh` (allow=false), `test_shell_allow_benign` ("ls -la /tmp" allow=true), `test_sql_denylist_drop_table`, `test_sql_denylist_delete_unbounded`, `test_sql_allow_with_where`, `test_tool_call_shell_exec_block`, `test_tool_call_sql_exec_block`, `test_tool_call_file_write_sensitive` (/etc/passwd), `test_tool_call_allow_benign` (read_file /tmp/data.txt), `test_secret_redaction_logged_not_blocked`, `test_denylist_case_insensitive` ("drop table users;" lowercase).

### budget.rs (inline)
`test_budget_consume_within_limit`, `test_budget_reject_exceeds_limit` (consumed unchanged on reject), `test_budget_overflow_protection` (u64::MAX no panic), `test_budget_tenant_isolation`, `test_budget_per_tenant_override`, `test_compute_cost_gpt4o` (1000×250k/1000 + 500×1M/1000 = 750k µ¢), `test_compute_cost_unknown_model_fallback` (mock 1 µ¢/1K), `test_check_and_consume_real_model` (gpt-4o-mini 10k+5k = 450k µ¢), `test_estimate_and_consume_fallback`.

### mcp.rs (inline)
`test_intercept_passthrough_non_tools_call`, `test_intercept_tool_call_allowed`, `test_intercept_tool_call_blocked` (-32603 + reasons).

### tests/integration_test.rs (integration)
`test_health_endpoint`, `test_chat_completions_mock_redaction`, `test_chat_completions_budget_enforcement` (repeated requests until 429), `test_mcp_intercept_tool_call_allowed`, `test_mcp_intercept_tool_call_blocked`, `test_policies_introspection` (step="2-policy-engine" + rule counts), `test_traces_recorded`, `test_tenant_isolation_budget` (two `x-tracevault-tenant` headers).

---

## 3. Exact Verification Commands (all inside services/proxy-rs)

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo test --lib          # inline unit tests
cargo test --tests        # integration tests
cargo test                # full suite
cargo build --release     # release build check
```
Expected: all pass, 0 warnings, ≥25 tests (12+ unit + 8 integration).

---

## 4. Risks & Edge Cases

| Risk | Mitigation |
|------|------------|
| Regex ReDoS / catastrophic backtracking | anchored fixed-prefix patterns; avoid nested quantifiers; `RegexBuilder::new(p).size_limit(10_000_000)` for defense-in-depth |
| Entropy false positives on code/base64 | thresholds per-pattern (3.5 keys / 2.5 env RHS); regex match FIRST, entropy as tie-breaker; Hybrid requires both |
| Unicode / CRLF / NBSP | `(?s)` for `.` across newlines; `\s` covers `\r\n`; tests with NBSP + mixed line endings |
| u64 micro-cent overflow | checked_/saturating_ everywhere; `BudgetError::Overflow` graceful; overflow tests verify no panic |
| Mutex contention on budget | per-tenant BTreeMap low contention OK for Step 2; Step 3 can swap dashmap/Redis incr |
| Malformed JSON in tool-call arguments | parse failure → no-match (allow) with log |
| Unknown model | mock pricing fallback, logged |
| Large payloads entropy cost | entropy computed only on matched slice ±32 bytes |

---

## 5. Commit Split (small, independently verified)

| Commit | Scope | Message | Verification |
|--------|-------|---------|--------------|
| C1 | redact.rs | `feat(redact): production secret patterns (14) + Shannon entropy hybrid` | `cargo test redact` |
| C2 | policy.rs | `feat(policy): compile denylist regex + tool-call rules; implement evaluate()` | `cargo test policy` |
| C3 | budget.rs | `feat(budget): integer micro-cent cost model per model; tenant overrides; overflow safety` | `cargo test budget` |
| C4 | mcp.rs | `feat(mcp): intercept tool/call with policy engine; JSON-RPC error on block` | `cargo test mcp` |
| C5 | main.rs | `feat(proxy): chat_completions uses real budget pricing; MCP intercept enabled` | `cargo test --lib` |
| C6 | tests/integration_test.rs | `test(integration): health, chat redaction, budget enforcement, MCP intercept, policies, traces, tenant isolation` | `cargo test --tests` |
| C7 | Cargo.toml (verify only, no change) | `chore: confirm no new deps needed for Step 2` | `cargo build --release` |
| C8 | PROGRESS.json, PROGRESS.md | `chore(progress): Step 2 complete with verification evidence` | full gate |

**Verification gate after each commit** before the next. C8 only after all prior pass.

---

## 6. Branch vs Single-Folder — RECOMMENDATION

**Work directly on `main` in the single main folder — NO worktree.** Step 2 is sequential feature work (each commit builds on the previous), only one subagent writes, no concurrent writers. Complies with the AGENTS.md hard rule. If a later step yields genuinely parallel independent units (e.g. Step 4 benchmarks + Step 5 replay-py), worktrees apply then.

---

## 7. File Change Summary (for the coder)

| File | Change |
|------|--------|
| `services/proxy-rs/src/redact.rs` | Major rewrite — 14 patterns, entropy, evolved types |
| `services/proxy-rs/src/policy.rs` | Major rewrite — compiled denylist, tool-call rules, `evaluate()` |
| `services/proxy-rs/src/budget.rs` | Major rewrite — pricing table, `compute_cost`, tenant overrides |
| `services/proxy-rs/src/mcp.rs` | New function body — `intercept()` |
| `services/proxy-rs/src/main.rs` | Moderate — wire real budget, enable MCP intercept |
| `services/proxy-rs/tests/integration_test.rs` | New file — 8 integration tests |
| `services/proxy-rs/Cargo.toml` | No changes (verify deps sufficient) |

---

**Plan complete.** Persisted by the orchestrator; `coder` will execute C1–C8 sequentially in the single main folder on `main`, running the verification gate after each commit.