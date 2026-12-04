# TraceVault Step 6 Implementation Plan — Next.js Flamegraph & Policy UI

## Executive Summary

Implement the four frontend surfaces in `apps/web` (Next.js 14.2.15, TypeScript strict, Tailwind, recharts): the interactive Trace Flamegraph Timeline, the Policy Rule Tester, the benchmark card/chart rendering the measured Step 4 results, and the global free-tier cold-start warm-up banner. Verification gates: `npm run lint`, `npm run typecheck`, `npm run build` — all must pass on `main`. **Single main folder on `main`, sequential commits — no worktree** (UI work is sequential and stateful; AGENTS.md hard rule).

**Ground rule for the implementer:** the endpoint contract sketches below were written from the plan author's reading; the Rust/Python source is authoritative. Read `services/proxy-rs/src/lib.rs` (+ `traces.rs`/`policy.rs`/`budget.rs`) for the ACTUAL `/v1/traces`, `/v1/policies`, `/v1/mcp/intercept`, `/v1/chat/completions` shapes and `services/replay-py/app/routers/*` for the replay shapes before writing types. If the plan and the code disagree, the code wins — report the discrepancy.

---

## 1. Page-by-Page Design

### (a) Trace Flamegraph Timeline — `/flamegraph`
Interactive span waterfall fed by the Rust proxy trace store. Loads paginated traces (`GET /v1/traces` with tenant filter + cursor), selects one for detail; `FlamegraphView` renders a `TimelineRow` per span scaled by `startMs/totalDurationMs`; per-span hover tooltips (name/duration/status), span click → detail drawer with full JSON; expandable tool-call sections (arguments/result formatted); `tracevault_meta` inline annotations (secret matches, tokens, cost microcents). Tenant filter chips + "Load more" via `next_cursor` + URL-hash trace selection. Skeleton loading, empty state with clear-filter, error banner with retry.

### (b) Policy Rule Tester — `/policy-tester`
Loads the policy introspection from `GET /v1/policies` (use the REAL response shape — rules/denylist counts/redaction config as the proxy actually returns), renders the rule table (kind, pattern, enabled/description as available), a sample textarea, and per-rule test outcomes (matched badge, redacted output, reason). If the proxy exposes no test endpoint, evaluate client-side with the same fetched patterns (document the choice). Read-only rules in Step 6; input validation (non-empty, max 10k chars); per-rule error badges.

### (c) Benchmark card/table — `/benchmark`
Renders `benchmarks/results.json` (committed Step 4 artifact) via build-time static import with `resolveJsonModule: true` (Option A — no runtime fetch, no CORS, type-safe). Metric cards (Rust p50/p99 vs Python p50/p99 at a highlighted QPS), grouped bar chart (recharts) of p50/p95/p99 across QPS levels for both proxies, RSS comparison table, link/pretty-print of the raw JSON. µs → ms for display (`/1000`).

### (d) Free-Tier Cold-Start Warm-Up Banner (global)
Client component (`"use client"`) rendered in `RootLayout` above `<main>`: pings proxy + replay `/health` on an interval (default 5 min, `setTimeout` recursion + `visibilitychange` pause, exponential backoff to 30 min on consecutive failures), per-service status (warm/cold/unreachable with color-blind-safe shapes), "Ping now" manual retry, session dismiss via `sessionStorage`. `role="status"` + `aria-live="polite"`.

---

## 2. Data Layer

**Direct client fetch** via existing `NEXT_PUBLIC_PROXY_URL`/`NEXT_PUBLIC_REPLAY_URL` (pattern already in `src/lib/api.ts`, `cache: "no-store"`) — NOT Next.js route handlers: public URLs, separate origins require CORS at the services anyway (deploy-time concern, Step 9), and client fetch enables the banner polling + pagination without server hops. Extend `src/types/index.ts` from the REAL contracts (traces list/detail with cursor, tracevault_meta, policies introspection, benchmark file shape matching `benchmarks/results.json`), extend `src/lib/api.ts` (`fetchTracesPaginated`, `fetchTraceDetail`, policy fetch/test helpers), `ApiError` rendering as inline banners.

---

## 3. Component Decomposition

Implement (replace stubs): `src/app/flamegraph/page.tsx`, `src/app/policy-tester/page.tsx`, `src/app/benchmark/page.tsx`; enhance `FlamegraphView.tsx`, `TimelineRow.tsx`, `PolicyEditor.tsx`, `RuleTestResult.tsx`, `BenchmarkChart.tsx`, `MetricCard.tsx`. New: `TraceDetailDrawer.tsx`, `TraceList.tsx`, `HighlightedText.tsx`, `ColdStartBanner.tsx`, `ui/Badge.tsx`. Keep as-is: `ui/{Button,Card,Input,Table}.tsx`, `lib/utils.ts`, next/tsconfig/package.json (recharts already a dep), `cold-start/page.tsx` (demo content only). Styling: Tailwind only, existing `cn`/slate scale, `sm:`/`lg:` breakpoints, semantic HTML + aria labels; no new dependencies; no dark mode in Step 6.

---

## 4. Tests & Verification Gates

**Build gates only for Step 6** (no unit-test runner scaffolded; visual/interaction correctness is Step 7's headless Playwright E2E — do not run Playwright in Step 6): `cd apps/web && npm run lint && npm run typecheck && npm run build` (all must pass; typecheck is strict with noUnusedLocals/Params). Manual dev-server smoke is a checklist item, not an automated gate.

---

## 5. Risks & Edge Cases

Interactivity → `"use client"` on pages + interactive components (layout stays a server component; banner is a separate client component); only `NEXT_PUBLIC_*` env reaches the bundle; large trace lists → "Load more" (no infinite scroll); recharts bundle acceptable (already a dep, bar chart only); Windows ports (web 3000 / proxy 8080 / replay 8000) documented via `scripts/dev.sh`, `localhost` for CORS; build determinism — commit `benchmarks/results.json` + `resolveJsonModule: true`, build fails loudly if missing; banner interval drift → recursive `setTimeout` + pause when hidden; trace detail fetched only on selection.

---

## 6. Commit Split (small, independently verified; gate after each)

- C1 `src/types/index.ts` + `src/lib/api.ts` — `feat(web): extend types + api for trace pagination, detail, policy introspection, benchmarks` — gate: typecheck
- C2 `src/components/ui/Badge.tsx` + `src/components/flamegraph/TraceList.tsx` — `feat(web): trace list with tenant filter + pagination cursor` — gate: lint + typecheck
- C3 `TimelineRow.tsx` + `TraceDetailDrawer.tsx` + `FlamegraphView.tsx` — `feat(web): interactive flamegraph waterfall with span selection + tool call accordion` — gate: lint + typecheck
- C4 `src/app/flamegraph/page.tsx` — `feat(web): flamegraph page wiring trace list + detail view` — gate: lint + typecheck + build
- C5 `HighlightedText.tsx` + `PolicyEditor.tsx` + `RuleTestResult.tsx` — `feat(web): policy tester rule table + sample input + redacted highlighting` — gate: lint + typecheck
- C6 `src/app/policy-tester/page.tsx` — `feat(web): policy tester page wiring policy fetch + test runner` — gate: lint + typecheck + build
- C7 `BenchmarkChart.tsx` + `MetricCard.tsx` + RSS table — `feat(web): benchmark chart with QPS selector + RSS comparison table` — gate: lint + typecheck
- C8 `src/app/benchmark/page.tsx` (static import results.json) — `feat(web): benchmark page with metric cards, chart, RSS table from results.json` — gate: lint + typecheck + build
- C9 `ColdStartBanner.tsx` + `layout.tsx` — `feat(web): global cold-start warm-up banner with polling + dismiss` — gate: lint + typecheck + build
- C10 `cold-start/page.tsx` demo content + PROGRESS ledger (orchestrator only)

---

## 7. Branch vs Single-Folder

Single folder, main. Purely `apps/web`, sequentially dependent commits, no parallel writers.

---

**Plan complete.** Persisted by the orchestrator; `coder` executes C1–C9 sequentially in the single main folder on `main`, verification gate after each commit; C10 is the orchestrator's.