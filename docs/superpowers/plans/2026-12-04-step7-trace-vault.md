# TraceVault Step 7 Implementation Plan — Full Self-Test Suite & Playwright E2E

## Executive Summary

Consolidate the repo gates (add the missing benchmarks-crate gate) and add headless Playwright E2E for the four Next.js pages against live services (proxy on :8080 with the mock upstream, replay on :8000, web dev server on :3000), started via `scripts/dev.sh`. Verification gates stay: `bash scripts/test_all.sh` (9 gates after D1) + `npm run lint` / `typecheck` / `build` + the E2E run itself. **Single main folder on `main`, sequential commits D1–D5 — no worktree** (config + test work, stateful, no parallel writers).

**Ground rule (carried from Step 6):** the plan's contract sketches were verified against the real sources by the orchestrator before persisting; where the plan and the code disagree, the code wins — discrepancies are recorded below under "Verification trail".

---

## 1. Self-Test Suite Consolidation

### 1.1 Current gates (`scripts/test_all.sh`, 8, ALL PASSING)

rust_fmt, rust_clippy, rust_test (services/proxy-rs), python_pytest (services/replay-py, 43), web_lint, web_typecheck, web_build, scripts_bash_n. Verified by the orchestrator via `bash scripts/test_all.sh --dry-run`.

### 1.2 Missing gate: benchmarks crate tests

`benchmarks/` is a separate Rust crate (its own Cargo.toml) whose unit tests are NOT covered by `rust_test` (which runs in services/proxy-rs). D1 adds a 9th gate `benchmarks_test` running `cargo test --manifest-path benchmarks/Cargo.toml` from the repo root. Existing gates' semantics and order unchanged.

---

## 2. Playwright E2E Scope — Four Journeys Against Live Services

### 2.1 Startup (Windows, ports 8080 / 8000 / 3000)

`scripts/dev.sh` already starts all three services with the right env (verified): proxy `CHRONOS_MOCK_UPSTREAM=true PROXY_PORT=8080`, replay uvicorn on 8000, web `PORT=3000 npm run dev`; it traps EXIT/INT/TERM for cleanup. Playwright's `webServer` entry reuses it: `command: bash ../../scripts/dev.sh`, `cwd: apps/web`, `url: http://localhost:3000`, `reuseExistingServer: !process.env.CI`.

### 2.2 CORS resolution (verified finding)

`services/proxy-rs` sets **no CORS headers** (orchestrator scan: zero matches for cors/CorsLayer). Browser fetches from :3000 to :8080/:8000 would be blocked. Resolution: dev-only `next.config.js` rewrites `/api/proxy/:path*` → `http://localhost:8080/:path*` and `/api/replay/:path*` → `http://localhost:8000/:path*`; the web app's `NEXT_PUBLIC_PROXY_URL` / `NEXT_PUBLIC_REPLAY_URL` are pointed at the same-origin rewrite paths via **process env in the Playwright `webServer.env` block** (Next.js inlines `NEXT_PUBLIC_*` at dev-server start from the process environment — it does NOT load a custom `.env.e2e` file; that is the one correction the orchestrator made to this plan).

### 2.3 Journeys and assertions

- **A — home + nav** (`e2e/home.spec.ts`): title contains TraceVault; 5 nav links; each route reachable; footer text present.
- **B — flamegraph** (`e2e/flamegraph.spec.ts`): seed 3 traces via API in `beforeAll` (2× `POST /v1/chat/completions` with `x-tracevault-tenant` headers tenant-alpha/tenant-beta + 1× `POST /v1/mcp/intercept` tools/call for tenant-alpha); assert list rows ≥ 3; tenant filter filters and Clear resets; clicking a row shows the waterfall note + the sample waterfall renders.
- **C — policy tester** (`e2e/policy-tester.spec.ts`): assert against the REAL live verdict, not an assumed one. Verified mechanics (services/proxy-rs/src/mcp.rs `intercept` + policy.rs `evaluate`): payload = serialized params; `looks_like_sql` matches the sample's SELECT/DROP; first matching SQL rule is `sql-drop-table` (`(?i)\bDROP\s+TABLE\b`), so the default sample (`web_search` with `"query": "SELECT * FROM users; DROP TABLE sessions;--"`) is **DENIED** with reason string `sql denylist: sql-drop-table (DROP TABLE statement)` and JSON-RPC error code -32603. The test asserts the DENIED badge, the reason substring, and the correlated trace id.
- **D — benchmark** (`e2e/benchmark.spec.ts`): four metric cards with real values from the committed `benchmarks/results.json` at QPS 50 (Rust p50 ≈ 0.49 ms etc. — read the real numbers at test time), percentile selector switches series, RSS table has one row per measured QPS level, raw-artifact link present.
- **E — cold-start banner** (`e2e/cold-start.spec.ts`): banner renders with per-service status (assert status ∈ {warm, cold, unreachable} — any is a pass, since a cold free-tier style host may legitimately be slow), "Ping now" re-checks, "Dismiss" hides for the session and stays hidden across navigation, reappears in a fresh context.

Test files: `apps/web/e2e/{home,flamegraph,policy-tester,benchmark,cold-start}.spec.ts` + `e2e/fixtures/seed-traces.ts`.

---

## 3. Playwright Config (Next 14 + Windows)

`apps/web/playwright.config.ts` (does not exist today — verified): testDir `./e2e`, chromium-only project (`devices['Desktop Chrome']`; Firefox/WebKit omitted to hold the CI time budget), baseURL `http://localhost:3000`, `trace: 'on-first-retry'`, `video: 'retain-on-failure'`, `screenshot: 'only-on-failure'`, headless, actionTimeout 15s / navigationTimeout 30s, `forbidOnly` in CI, one webServer entry (dev.sh) with `CHRONOS_MOCK_UPSTREAM=true PROXY_PORT=8080 REPLAY_PORT=8000 PORT=3000 RUST_LOG=warn` plus `NEXT_PUBLIC_PROXY_URL=http://localhost:3000/api/proxy` and `NEXT_PUBLIC_REPLAY_URL=http://localhost:3000/api/replay` in `env`. package.json gains `"test:e2e": "playwright test"`. `.gitignore` already covers playwright-report/ and test-results/ (verified — no change).

`playwright` is already a devDependency (1.48.0 — verified). Chromium itself needs `npx playwright install chromium` (~150 MB download); D1 runs it and reports the honest result — if the install fails, the test files/config/CI still land and the failure is recorded verbatim (never fake a passing E2E run).

---

## 4. Commit Split (small, independently verified; gate after each)

- **D1** `scripts/test_all.sh` (9th gate) + `apps/web/playwright.config.ts` + `apps/web/next.config.js` rewrites + `apps/web/package.json` (`test:e2e`) + chromium install — gate: `bash scripts/test_all.sh --dry-run` lists 9 gates, web lint/typecheck, honest install result.
- **D2** `e2e/fixtures/seed-traces.ts` + `home.spec.ts` + `cold-start.spec.ts` — gate: web build + `bash scripts/test_all.sh` (9 gates).
- **D3** `e2e/flamegraph.spec.ts` — gate: web build + `bash scripts/test_all.sh`.
- **D4** `e2e/policy-tester.spec.ts` — gate: web build + `bash scripts/test_all.sh`.
- **D5** `e2e/benchmark.spec.ts` + full E2E run — gate: web build + `bash scripts/test_all.sh` + `npm run test:e2e` all specs PASS.

## 5. Risks

CORS (resolved via dev-only rewrites — D1 smoke-checks the proxy through the rewrite path); banner flakiness (any warm/cold/unreachable status passes; ping-now re-check); Windows process cleanup (dev.sh trap + `reuseExistingServer` locally); mock-upstream determinism (fixed seed, API-seeded traces); benchmark build determinism (committed results.json + resolveJsonModule); chromium install failure (report verbatim, manual step); NVIDIA 429 storm killing dispatches (small chunks; per the Step 6 precedent the orchestrator executes bounded config chunks directly and records it in the ledger).

## 6. Branch vs Single-Folder

Single folder, main. Config + test files, sequential dependencies, no parallel writers.

## Verification trail (orchestrator, before persisting this plan)

- `grep -riE "cors|CorsLayer" services/proxy-rs/src/` → zero matches (CORS gap confirmed).
- `bash scripts/test_all.sh --dry-run` → 8 gates, no benchmarks gate (confirmed).
- `scripts/dev.sh` → CHRONOS_MOCK_UPSTREAM/PROXY_PORT/REPLAY_PORT/WEB_PORT env + trap cleanup (confirmed).
- `apps/web/package.json` → `"playwright": "1.48.0"` devDependency; no playwright.config.ts (confirmed).
- `policy.rs evaluate()` lines 303–366 + `mcp.rs intercept()` lines 81–139 → DENY mechanics and exact reason string `sql denylist: sql-drop-table (DROP TABLE statement)` (confirmed).
- `.gitignore` → playwright-report/ + test-results/ already ignored (confirmed).
- Correction applied to the planner's draft: `.env.e2e` is not auto-loaded by Next.js; `NEXT_PUBLIC_*` overrides go through the Playwright `webServer.env` process env.

**Plan complete.** Persisted by the orchestrator; D1–D5 execute sequentially in the single main folder on `main`, verification gate after each commit.