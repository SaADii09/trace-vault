# Sequential Build Steps — TraceVault (`STEPS.md`)

Update `PROGRESS.json` and `PROGRESS.md` before and after every step.

- **Step 0 — Environment Check:** Verify `rustc`, `cargo`, `python`, `node`, `npm`, `git`.
- **Step 1 — Monorepo Scaffold:** Create `services/proxy-rs`, `services/replay-py`, `apps/web`, `benchmarks`, `scripts`, `infra/aws-optional`, `.env.example`.
- **Step 2 — Rust Policy Engine & Secret/Budget Guards:** Implement regex/entropy secret scanner, tool-call policy rules, integer token budget counter, and `>=12` unit tests (`cargo test`).
- **Step 3 — Axum Proxy, Trace Store & Mock Upstream:** Expose `/health`, `/v1/chat/completions`, `/v1/mcp/intercept`, `/v1/traces`, `/v1/policies` with SQLite/Neon + in-memory/Upstash fallbacks + integration tests.
- **Step 4 — Proxy Overhead Benchmark (Rust vs Python):** Measure added `p50`/`p95`/`p99` ms & idle/loaded RSS MB against an equivalent Python FastAPI proxy against a local mock upstream; save `benchmarks/results.json` + `REPORT.md`.
- **Step 5 — Python FastAPI Trajectory Replay & Evals:** Implement `/health`, `/replay/run`, `/replay/diff` + `pytest`.
- **Step 6 — Next.js Flamegraph & Policy UI:** Interactive trace waterfall, policy tester, benchmark card, cold-start banner; verify `npm run build`.
- **Step 7 — Full Self-Test & Playwright E2E:** Run `cargo test`, `pytest`, `npm run build`, and headless Playwright E2E.
- **Step 8 — GitHub Actions CI:** `.github/workflows/ci.yml`.
- **Step 9 — Free-First Deploy + Optional AWS:** `render.yaml`, HF Spaces `Dockerfile`, `apps/web/vercel.json`, and optional `infra/aws-optional/`.
