# Build Progress — TraceVault (`PROGRESS.md`)

> **Status:** `in_progress` · **Current Step:** `4` · **JSON:** [`PROGRESS.json`](./PROGRESS.json)
> **Last updated:** 2026-12-04T01:14:03+05:00 by `worker-trace-vault`
>
> **Step 0 evidence (2026-12-03):** rustc/cargo 1.99.1, Python 3.13.1, node v26.14.0, npm 11.19.0, git 2.56.1.windows.1; `opencode.json` valid JSON; `switch-model.mjs show` NVIDIA-only chains verified; clean tree at `d8fbe43`; no toolchain manifests present, so no Rust/TS/Python gates apply yet (Step 1 scaffold).

| Step | Title | Status | Notes |
|---:|---|---|---|
| 0 | Environment & Toolchain Verification | `complete` | Full toolchain verified 2026-12-03; board Step 0 ack posted to projects/trace-vault |
| 1 | Monorepo Scaffold & Env Templates | `complete` | Six sequential merges, gate re-run on main after each (e3eb6e8, 7b6d4b2, 11cf6c3, ba07d0a, 0745a1f, 40119d2); final `test_all.sh`: ALL 8 GATES PASSED; next 14.2.35 security bump applied |
| 2 | Rust Policy Firewall & Budget Guards | `complete` | 44 tests PASS (36 unit + 8 integration); fmt/clippy/release gates PASS; commits 2ae7ec4→81ec6d6→ac0923a→133969a→e2ce4cb→73c57e7; coder session died of HTTP 429 mid-run, model-health switch to step-256k (02f3ad2), work re-verified independently |
| 3 | Axum Proxy, Trace Store & Mock Upstream | `complete` | 68 tests PASS (51 unit + 17 integration) verified by orchestrator; C1-C11 (207925a→1399747); note: sqlite DATABASE_URL needs `?mode=rwc` or it falls back to in-memory — carry into Step 9 manifests |
| 4 | Rust vs Python Proxy Overhead Benchmark | `complete` | Full matrix measured + committed 773bfd7 (results.json + REPORT.md): Rust overhead p50 488-512us flat vs Python 2250-3729us (4.4-7.4x); p99 Rust <=758us vs Python up to 83.6ms under load; RSS 13MB vs 58-82MB; harness-load caveat documented |
| 5 | Python Trajectory Replay & Pytest | `complete` | 43 pytest PASS, ruff/black clean; commits 87f680a→9da4942; diff engine + /replay/diff + goldens + round-trip; integrity trail in ledger notes |
| 6 | Next.js Flamegraph & Policy UI | `complete` | ALL 8 REPO GATES PASS (web lint/typecheck/build + rust + pytest + bash -n); commits eda9fc3→320407e (C1-C10); contract corrections: no span-detail endpoint (UI-side sample waterfall, documented), /v1/policies exposes no rule patterns (tester POSTs real /v1/mcp/intercept and shows live verdict), benchmark page statically imports results.json; C4-C10 orchestrator-implemented after the 429 storm killed both coder dispatches (recorded in ledger) |
| 7 | Full Self-Test Suite & Playwright E2E | `pending` | |
| 8 | GitHub Actions CI & Acceptance Check | `pending` | |
| 9 | Free-First Deploy Manifests & Optional AWS IaC | `pending` | |
