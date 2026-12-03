# TraceVault Step 1 Implementation Plan — Monorepo Scaffold & Env Templates

---

## 1. Exact Directory/File Layout for Step 1

```
trace-vault/
├── .env.example                           # Root env template (all services)
├── .gitignore                             # Standard monorepo ignores
├── PROGRESS.json / PROGRESS.md / STEPS.md / SPEC.md / AGENTS.md / AGENT_INSTRUCTIONS.md
├── docs/
│   ├── SUBAGENT_SETUP_GUIDE.md            # Reference
│   └── superpowers/
│       └── plans/
│           └── 2026-12-03-step1-trace-vault.md  # This plan
├── services/
│   ├── proxy-rs/
│   │   ├── Cargo.toml                     # axum 0.7, hyper 1.1, reqwest 0.12, tokio 1.40, serde, sqlx, tracing, clap, anyhow
│   │   ├── src/
│   │   │   ├── main.rs                    # Entry: builds router, binds 0.0.0.0:8080, CHRONOS_MOCK_UPSTREAM flag
│   │   │   ├── policy.rs                  # PolicyEngine stub: regex/entropy redaction, shell/SQL denylist, token budget (u64 micro-cents)
│   │   │   ├── redact.rs                  # SecretScanner struct + scan() returning RedactionReport
│   │   │   ├── budget.rs                  # BudgetTracker: check_and_consume(tenant_id, estimated_tokens) -> Result<(), BudgetExceeded>
│   │   │   ├── mcp.rs                     # MCP JSON-RPC types + intercept logic stub
│   │   │   ├── traces.rs                  # TraceStore trait + InMemoryTraceStore + SQLiteTraceStore stubs
│   │   │   └── mock_upstream.rs           # MockOpenAIUpstream: deterministic responses when CHRONOS_MOCK_UPSTREAM=true
│   │   └── tests/
│   │       └── integration_test.rs        # Placeholder (empty mod for now)
│   └── replay-py/
│       ├── pyproject.toml                 # fastapi, uvicorn, pydantic, pydantic-settings, pytest, httpx, sqlalchemy, aiosqlite
│       ├── app/
│       │   ├── __init__.py
│       │   ├── main.py                    # FastAPI app + lifespan, includes routers
│       │   ├── config.py                  # Settings from .env (pydantic-settings)
│       │   ├── routers/
│       │   │   ├── __init__.py
│       │   │   ├── health.py              # GET /health -> {"status":"ok"}
│       │   │   ├── replay_run.py          # POST /replay/run stub
│       │   │   └── replay_diff.py         # POST /replay/diff stub
│       │   ├── models/
│       │   │   ├── __init__.py
│       │   │   └── trajectory.py          # Pydantic models: Trajectory, ToolCall, Step, DiffResult
│       │   └── services/
│       │       ├── __init__.py
│       │       ├── replay_engine.py       # DeterministicReplayEngine stub
│       │       └── diff_engine.py         # TrajectoryDiffEngine stub
│       └── tests/
│           ├── __init__.py
│           ├── test_health.py             # pytest for /health
│           └── conftest.py                # pytest fixtures
├── apps/
│   └── web/
│       ├── package.json                   # next 14.2.15, react 18, typescript 5, tailwindcss 3, @vercel/analytics, recharts, playwright (dev)
│       ├── tsconfig.json                  # Strict TS config, path aliases @/*
│       ├── next.config.js                 # output: 'standalone', images: { remotePatterns: [] }
│       ├── .env.example                   # Web-specific env (NEXT_PUBLIC_PROXY_URL, NEXT_PUBLIC_REPLAY_URL)
│       ├── src/
│       │   ├── app/layout.tsx, page.tsx, globals.css
│       │   ├── app/flamegraph/page.tsx    # Trace Flamegraph Timeline (stub)
│       │   ├── app/policy-tester/page.tsx # Policy Rule Tester (stub)
│       │   ├── app/benchmark/page.tsx     # Rust vs Python Proxy Overhead Chart (stub)
│       │   ├── app/cold-start/page.tsx    # Free-Tier Cold-Start Warm-Up Banner (stub)
│       │   ├── components/ui/             # Shadcn-style primitives — stubs
│       │   ├── components/flamegraph/     # FlamegraphView, TimelineRow — stubs
│       │   ├── components/policy/         # PolicyEditor, RuleTestResult — stubs
│       │   ├── components/benchmark/      # BenchmarkChart, MetricCard — stubs
│       │   ├── lib/api.ts, lib/utils.ts
│       │   └── types/index.ts             # Shared TS interfaces
│       └── public/favicon.ico
├── benchmarks/
│   ├── Cargo.toml                         # Separate bench crate: criterion, reqwest, tokio
│   ├── benches/proxy_overhead.rs          # Criterion benches stub
│   └── scripts/run_benchmarks.sh          # Orchestrates: starts mock upstream, runs both benches, emits benchmarks/results.json
├── scripts/
│   ├── dev.sh                             # (T5, after merges) starts all 3 services concurrently
│   ├── test_all.sh                        # (T5, after merges) cargo test, pytest, npm run build, lint, typecheck
│   ├── fmt_check.sh                       # cargo fmt --check, npx prettier --check, black --check
│   └── clippy_check.sh                    # cargo clippy -- -D warnings
├── infra/aws-optional/
│   ├── main.tf, variables.tf, outputs.tf  # Placeholders (commented)
└── .github/workflows/ci.yml               # Placeholder (Step 8 will fill)
```

---

## 2. Task Breakdown (5 Units: T1–T4 parallel, T5 sequential after merges)

| Unit | Purpose | Agent | File Scope (Non-Overlapping) | Verification Commands |
|------|---------|-------|------------------------------|------------------------|
| **T1** | Rust proxy-rs scaffold | `coder` | `services/proxy-rs/**` | `cd services/proxy-rs && cargo check && cargo fmt --check && cargo clippy -- -D warnings` |
| **T2** | Python replay-py scaffold | `coder` | `services/replay-py/**` | `cd services/replay-py && python -m pytest tests/test_health.py -v && python -m py_compile app/main.py` |
| **T3** | Next.js web scaffold | `coder` | `apps/web/**` | `cd apps/web && npm ci && npm run lint && npm run typecheck && npm run build` |
| **T4** | Benchmarks, scripts, infra, root configs | `fast-worker` | `benchmarks/**`, `scripts/` EXCEPT `dev.sh`+`test_all.sh` (T5), `infra/aws-optional/**`, `.env.example`, `.gitignore` | `test -f .env.example && test -f benchmarks/benches/proxy_overhead.rs && test -f scripts/fmt_check.sh && test -f scripts/clippy_check.sh && test -f infra/aws-optional/main.tf` |
| **T5** | Cross-service dev/test orchestration entrypoints | `fast-worker` | `scripts/dev.sh`, `scripts/test_all.sh` ONLY | `bash -n scripts/dev.sh && bash -n scripts/test_all.sh` (syntax check; no live runs) |

> **Parallelism:** T1, T2, T3, T4 run in parallel (4 worktrees). T5 runs after all four merges (sequential gate).
> **Git/board/ledger:** all git commits, merges, PROGRESS updates and board posts are performed by the ORCHESTRATOR, never by subagents.

---

## 3. Worktree Strategy & Merge Order

```bash
git worktree add ../trace-vault-t1 -b scaffold/proxy-rs HEAD -q   # T1: proxy-rs
git worktree add ../trace-vault-t2 -b scaffold/replay-py HEAD -q  # T2: replay-py
git worktree add ../trace-vault-t3 -b scaffold/web HEAD -q        # T3: web
git worktree add ../trace-vault-t4 -b scaffold/infra-scripts HEAD -q  # T4
```

**Merge order (sequential, full verification gate after each):** `scaffold/proxy-rs` -> `scaffold/replay-py` -> `scaffold/web` -> `scaffold/infra-scripts` -> T5 on merged main -> C9 ledger commit.

---

## 4. Exact Verification Commands & Dependency Pins (toolchain: rustc/cargo 1.99.1, Python 3.13.1, node 26.14.0, npm 11.19.0)

### Rust (proxy-rs) — edition 2021
Cargo.toml pins: axum 0.7, hyper 1.1, reqwest 0.12 (json + rustls-tls), tokio 1.40 (full), serde 1.0, serde_json 1.0, sqlx 0.8 (runtime-tokio-rustls, sqlite, chrono, uuid), tracing 0.1, tracing-subscriber 0.3, anyhow 1.0, clap 4.5 (derive+env), uuid 1.8, chrono 0.4, regex 1.10.

### Python (replay-py)
requires-python >=3.13; fastapi 0.115.*, uvicorn[standard] 0.32.*, pydantic 2.10.*, pydantic-settings 2.6.*, sqlalchemy 2.0.*, aiosqlite 0.20.*, httpx 0.28.*; dev extras pytest 8.3.*, pytest-asyncio 0.23.*, ruff 0.8.*, black 24.10.*.

### Next.js (web)
packageManager npm@11.19.0, engines node >=26.0.0; next 14.2.15, react/react-dom 18.3.1, typescript 5.6.3, tailwindcss 3.4.14, recharts 2.15.0, @vercel/analytics 1.4.1; dev @types/node 22.7.5, @types/react 18.3.11, eslint 8.57.1, eslint-config-next 14.2.15, playwright 1.48.0, prettier 3.3.3. Avoid `next dev --turbo`.

---

## 5. Free-First Deployment Targets & `.env.example` Keys (placeholders only, never real secrets)

Vercel (web): NEXT_PUBLIC_PROXY_URL=http://localhost:8080, NEXT_PUBLIC_REPLAY_URL=http://localhost:8000, VERCEL_PROJECT_ID=, VERCEL_ORG_ID=
Render: RENDER_SERVICE_NAME_PROXY=, RENDER_SERVICE_NAME_REPLAY=, DATABASE_URL=
HF Spaces: HF_SPACE_PROXY=, HF_TOKEN=
Neon: NEON_DATABASE_URL=postgresql://user:pass@ep-xxx.region.aws.neon.tech/db, NEON_PROJECT_ID=
Upstash: UPSTASH_REDIS_REST_URL=https://xxx.upstash.io, UPSTASH_REDIS_REST_TOKEN=
Local: CHRONOS_MOCK_UPSTREAM=true, RUST_LOG=debug, PYTHONPATH=services/replay-py, PROXY_PORT=8080, REPLAY_PORT=8000, WEB_PORT=3000
Policy: PROXY_SECRET_REDACTION_ENABLED=true, PROXY_SHELL_DENYLIST_ENABLED=true, PROXY_SQL_DENYLIST_ENABLED=true, PROXY_DEFAULT_TOKEN_BUDGET_MICROCENTS=1000000 ($10.00 in micro-cents)
Replay: REPLAY_GOLDEN_TRAJECTORIES_DIR=services/replay-py/golden, REPLAY_DIFF_THRESHOLD=0.01
Benchmarks: BENCHMARK_ITERATIONS=100, BENCHMARK_WARMUP_ITERATIONS=10

---

## 6. Risks & Edge Cases

| Risk | Mitigation |
|------|------------|
| Node 26 + Next.js 14.2 compatibility | Pin next 14.2.15 exactly; avoid Turbopack (`next dev --turbo`) |
| Rust edition 2021 vs 2024 | Explicit `edition = "2021"` per crate; no root workspace Cargo.toml |
| Python 3.13 + pydantic 2.10 | Pin exact versions; pytest on 3.13 |
| Windows vs Linux paths in scripts | `bash scripts/...` via Git Bash/WSL; document in script headers |
| Offline/cached installs | Commit Cargo.lock / package-lock.json; honest reporting if installs fail |
| CHRONOS_MOCK_UPSTREAM flag shared by both services | Defined in root .env.example; read via std::env::var / os.getenv |
| SQLite vs Neon fallback | TraceStore trait swaps impl; in-memory default for tests |

---

## 7. Suggested Commit Split (small, independently verified)

| Commit | Scope | Message |
|--------|-------|---------|
| C1 | proxy-rs Cargo.toml + src/** | `scaffold(proxy-rs): crate manifest + 7 module stubs` |
| C2 | proxy-rs tests/integration_test.rs | `scaffold(proxy-rs): empty integration test placeholder` |
| C3 | replay-py pyproject + app/** + tests/** | `scaffold(replay-py): FastAPI package with health/replay routers, models, services, pytest suite` |
| C4 | apps/web/** | `scaffold(web): Next.js 14.2 app router skeleton with 4 feature pages + shared lib/types/components` |
| C5 | benchmarks/** | `scaffold(benchmarks): Criterion bench crate + proxy overhead bench stub + runner script` |
| C6 | scripts/fmt_check.sh, scripts/clippy_check.sh | `scaffold(scripts): fmt/clippy check scripts` |
| C7 | infra/aws-optional/** | `scaffold(infra): optional AWS Terraform placeholders (commented)` |
| C8 | .env.example, .gitignore | `scaffold(root): free-first env template + monorepo gitignore` |
| C9 | PROGRESS.json, PROGRESS.md | `chore(progress): mark Step 1 complete with verification evidence` |

Verification gates run after each commit; C9 only after all prior verifications pass. Final board post to `projects/trace-vault` tagging the orchestrator with `--label state=ready-to-post` at Step completion (per-step updates without that label).