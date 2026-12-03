# TraceVault Step 4 Implementation Plan — Proxy Overhead Benchmark (Rust vs Python)

## Executive Summary

**Goal:** Measure the added proxy overhead of the Rust axum proxy (`services/proxy-rs`) versus an equivalent Python FastAPI proxy (`services/proxy-py`, new), both driving the **same deterministic local mock upstream** (`CHRONOS_MOCK_UPSTREAM=true`). Record exact **p50/p95/p99 latency (ms→us in artifacts)** and **idle/loaded RSS (MB)** into `benchmarks/results.json` + `benchmarks/REPORT.md`. **Never fabricate numbers** — the harness produces real measurements or writes nothing and reports why.

**Work mode:** Per the AGENTS.md hard rule — the two unit groups have disjoint file scopes and run as parallel writers on separate branches in worktrees; merges are sequential with the verification gate after each. The final benchmark RUN (which writes results artifacts) is the orchestrator's step after everything merges.

---

## 1. Benchmark Methodology

### 1.1 What Is Measured: Proxy-Added Latency
- **Baseline (direct-to-mock):** client → mock in-process (no proxy) — Rust driver calls `MockOpenAIUpstream::respond()` directly; the Python side calls its ported mock in-process.
- **Rust proxy overhead:** (client → Rust proxy → mock) − baseline.
- **Python proxy overhead:** (client → Python proxy → mock) − baseline (its own ported mock).

### 1.2 Load Profile
QPS levels 10/50/100/200/500; concurrency fixed at QPS via semaphore; 30s sustained + 10s warmup per config; payload `{"model":"gpt-4o","messages":[{"role":"user","content":"x".repeat(1000)}]}` (~250 prompt tokens); **5 independent runs per config** (full process restart); median across runs is the headline.

### 1.3 Statistics
Custom percentile computation (not Criterion — we need full HTTP latency distributions under sustained load): p50/p95/p99 from all successful in-window samples; report raw min/max/mean/stddev too; no automatic outlier removal.

### 1.4 Hardware/OS Capture (every run)
CPU model + logical cores + total RAM + OS version + rustc/python versions + proxy commit hash + UTC timestamp (via `sysinfo` on the Rust side, `platform`/`os` on Python).

---

## 2. Python-Side Equivalent Proxy — NEW service `services/proxy-py/`

Layout: `pyproject.toml`, `app/{__init__,main,config}.py`, `app/routers/{__init__,health,chat,mcp,traces,policies}.py`, `app/models/{__init__,proxy}.py`, `app/services/{__init__,mock_upstream,policy_engine,budget,redact,mcp_intercept,trace_store}.py`, `app/middleware/{__init__,trace_middleware}.py`, `tests/{__init__,conftest,test_health,test_chat_completions,test_mcp_intercept,test_mock_determinism}.py`, `README.md`.

**"Equivalent" = exact ports (verified by tests):** identical 5 routes + schemas; **byte-identical** deterministic mock (same hash → same id/system_fingerprint/usage math chars÷4); same 14 redaction patterns + entropy thresholds + overlap resolution; same denylist rule IDs (shell 5, SQL 4, tool-call 4) and matching logic; same micro-cent pricing table + tenant override + overflow semantics (Python `int` — unbounded, no floats); same JSON-RPC intercept shape (-32603 block, trace_id in result/error.data); same InMemoryTraceStore + cursor encoding; `x-tracevault-tenant` header.

**Out of scope (honest):** SQLite/Neon/Upstash stores (in-memory only — persistence adds I/O noise), live upstream (501 in both), streaming, TLS, and any axum-grade performance claims beyond measured numbers.

Deps: fastapi 0.115.*, uvicorn[standard] 0.32.*, pydantic 2.10.*, pydantic-settings 2.6.*, httpx 0.28.*, regex 2024.11.*; dev: pytest 8.3.*, pytest-asyncio 0.23.*, ruff 0.8.*, black 24.10.*.

**Critical cross-language requirement:** `tests/test_mock_determinism_cross_lang.py` — feed the same JSON to the Rust mock and the Python mock, assert byte-identical `id`/`system_fingerprint`/`usage`/content. Without this the two proxies' overheads are not comparable. If exact byte-parity is impossible (e.g. hash algorithm differences), report it honestly and normalize the comparison via the mock-response hash instead.

---

## 3. Rust-Side Benchmark Harness — `benchmarks/` (custom async runner, NOT criterion)

Layout: `Cargo.toml` (add sysinfo, portpicker, clap, anyhow), `src/lib.rs` (BenchmarkConfig, RunResult, Percentiles, RssSample), `src/stats.rs` (percentile computation — unit-tested with known inputs), `src/rss_sampler.rs` (sysinfo per-PID RSS, cross-platform), `src/mock_client.rs` (in-process baseline via `MockOpenAIUpstream`), `src/drivers/{mod,rust_driver,python_driver}.rs` (ProxyDriver trait; RustDriver spawns `cargo run --release --bin trace-vault-proxy`; PythonDriver spawns `python -m uvicorn app.main:app` in services/proxy-py), `src/runner.rs` (warmup + QPS windows + RSS sampling + percentiles), `src/bin/benchmark_runner.rs` (CLI: `--proxy rust|python --qps 10,50,100,200,500 --runs 5 --out ...`), `benches/proxy_overhead.rs` (thin `cargo bench`-compatible wrapper calling the runner).

Key points: ephemeral ports via `portpicker` (or bind 0 + read local_addr; retry on ADDRESS_IN_USE); latency recorded in µs; RSS sampled every 500ms (idle = post-warmup pre-load; loaded = median under load); the Rust harness drives BOTH proxies (identical methodology); in-process baseline calls only — no HTTP hop to a standalone mock server.

---

## 4. Output Artifacts

`benchmarks/results.json` — written ONLY by the runner; schema: schema_version, timestamp_utc, hardware{cpu_model,cpu_cores_logical,total_ram_gb,os,rust_version,python_version}, proxies{rust,python}(name, commit, build_profile/python_executable), benchmark_config(qps_levels, duration_seconds, warmup_seconds, runs_per_config, payload_chars), results{rust,python}{baseline_direct_mock_us{p50,p95,p99,samples}, by_qps{<qps>{runs[5×{p50_us,p95_us,p99_us,rss_idle_mb,rss_loaded_mb,samples}], median{...}, overhead_us{p50,p95,p99}}}}, notes. Latencies µs, RSS MB (1024² bytes), overhead = proxy_path − baseline.

`benchmarks/REPORT.md` — generated from the same run: methodology, median-overhead table per QPS for both proxies, RSS table, honest caveats (in-process mock bypasses network; single-machine noise; GIL behavior for CPU-bound redaction/entropy; optional CI subset), reproducibility commands.

**Hard invariants:** if the harness cannot run (missing proxy binary, port failure, crash), it writes NOTHING and exits non-zero with a clear reason. `scripts/run_benchmarks.sh` gains a real implementation (phases: start Rust proxy → run rust config → start Python proxy → run python config → baselines → emit results.json + REPORT.md) with `--dry-run` printing commands only.

---

## 5. Verification Commands

`bash -n` on scripts; `python -m py_compile` + pytest per proxy-py commit; `cargo build --release --bin benchmark_runner`; `cargo test --manifest-path benchmarks/Cargo.toml` (stats unit tests); `bash benchmarks/scripts/run_benchmarks.sh --dry-run`; `bash scripts/test_all.sh --dry-run` after adding the optional benchmarks gate (runs last, only when results.json is absent or `--force-benchmarks`).

---

## 6. Risks & Edge Cases

Windows ephemeral-port races (portpicker + retry); CPU frequency-scaling noise (5-run medians + documented caveat); Python import/JIT cold start (10s warmup, process restarts); cargo bench compile times (harness is a `[[bin]]` — build once, run binary); long runtime (~30+ min full matrix — CI may run a subset); machine load during measurement; mock determinism mismatch (cross-lang byte-parity test is mandatory); per-PID RSS (sample the proxy PID only); harness stats bugs (unit-test percentiles with known inputs).

---

## 7. Commit Split

**Group A — `services/proxy-py/**` (coder A):**
C1 scaffold (pyproject, config, main) · C2 models · C3 mock_upstream · C4 redact · C5 budget · C6 policy_engine · C7 mcp_intercept · C8 trace_store · C9 five routers wired · C10 cross-lang determinism test. Gate per commit: the matching pytest file.

**Group B — `benchmarks/**` (coder B):**
C11 Cargo.toml deps · C12 lib + stats + rss_sampler + mock_client · C13 drivers (ProxyDriver + both drivers) · C14 runner · C15 benchmark_runner CLI · C16 benches wrapper · C17 run_benchmarks.sh full implementation. Gate per commit: `cargo build --release --bin benchmark_runner` / `cargo test --manifest-path benchmarks/Cargo.toml` / `bash -n`. **Do NOT execute the full benchmark run** (needs both proxies live — the orchestrator runs it after merges).

**Group C — `scripts/test_all.sh` (fast-worker, after B):** C18 optional benchmarks gate (dry-run verified).

**Group D — orchestrator:** C19 PROGRESS ledger + final benchmark execution + board updates.

---

## 8. Branch vs Worktree Decision

Two parallel writers with disjoint scopes (`services/proxy-py/**` vs `benchmarks/**`) → worktrees justified by the hard rule: `../trace-vault-b1` branch `scaffold/proxy-py` (coder A) and `../trace-vault-b2` branch `feat/benchmark-harness` (coder B). Sequential merges (b1 → b2 → C18) with the full verification gate after each; worktrees removed with their branches immediately after merging. Group C (test_all.sh) merges after B. The benchmark RUN + results artifacts are orchestrator-only.

---

## 9. File Change Summary

| File | Change |
|------|--------|
| `services/proxy-py/**` (~20 files) | New FastAPI proxy — exact port of the Rust policy proxy for benchmark comparison |
| `benchmarks/Cargo.toml` | sysinfo, portpicker, clap, anyhow |
| `benchmarks/src/**` | New harness library + drivers + runner + CLI bin |
| `benchmarks/benches/proxy_overhead.rs` | Thin cargo-bench wrapper |
| `benchmarks/scripts/run_benchmarks.sh` | Full orchestration + dry-run |
| `scripts/test_all.sh` | Optional benchmarks gate (runs last) |
| `PROGRESS.json/.md`, board | Orchestrator (C19) |

---

**Plan complete.** Persisted by the orchestrator; group A and B dispatch in parallel worktrees; group C after B; group D (ledger + real benchmark run) by the orchestrator.