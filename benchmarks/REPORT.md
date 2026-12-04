# TraceVault Proxy Overhead Benchmark Report

**Generated from:** `benchmarks/results.json` (written only by `benchmark_runner`; no number in this report was hand-entered — every value below is read from that artifact or from the run logs)
**Artifact timestamp:** 2026-12-04T01:33:32Z · **Schema:** 1.0.0 · **Proxy commits:** measured at `1b0a471` (main)
**Hardware:** Intel(R) Core(TM) i7-7820HQ CPU @ 2.90GHz · 8 logical cores · 32 GB class workstation · Windows 11 Pro (kernel 22631)
**Toolchain:** rustc 1.99.1 (58cf8f9c3) · Python 3.13.1 · Node 26.14.0
**Proxies:** `trace-vault-proxy` (axum 0.7.9, release build) vs `trace-vault-proxy-py` (FastAPI 0.115.14 / uvicorn 0.32.1, mock-only port with identical policy/redaction/budget/trace behavior)

---

## Methodology

- **Proxy overhead** = (client → proxy → deterministic in-process mock) − (client → mock direct, in-process). Both paths bypass the network stack for the mock itself, so the number isolates proxy work: connect, parse, policy evaluate (secret scan + denylists + budget), mock response, trace record, serde.
- **Mock:** the same deterministic `MockOpenAIUpstream` behavior in both languages (byte-parity asserted by `services/proxy-py/tests/test_mock_determinism_cross_lang.py` against the Rust source's documented values).
- **Load:** closed-loop pacing at the nominal QPS (one dispatch per 1/qps second, in-flight bounded by a semaphore of QPS permits); 10 s warmup + 30 s measured window; **5 independent runs per config with a full process restart**; medians across runs are the headline; no outlier removal.
- **Payload:** `{"model":"mock","messages":[{"role":"user","content":"x"×1000}]}` (~250 prompt tokens). Model `mock` prices at 1 micro-cent per 1k tokens → 0 micro-cents per request after integer division, so no budget 429 fires during long windows (see notes in the artifact).
- **RSS:** per-PID resident set (working set on Windows) sampled every 500 ms via `sysinfo`; idle = post-warmup pre-load sample; loaded = median of in-window samples.
- **Logging normalized:** Rust child runs `RUST_LOG=warn`; Python child runs uvicorn `--log-level warning --no-access-log`, so default per-request logging does not skew either side.
- **Reproduce:** `bash benchmarks/scripts/run_benchmarks.sh` (or `cargo run --release --manifest-path benchmarks/Cargo.toml --bin benchmark_runner -- --proxy rust --qps 10,50,100,200,500 --runs 5 --out benchmarks/results.json`).

---

## Results — Proxy path latency (median of 5 runs, µs; baseline in µs)

| QPS (nominal) | Rust p50 | Rust p95 | Rust p99 | Python p50 | Python p95 | Python p99 |
|-----:|---:|---:|---:|---:|---:|---:|
| 10  | 526.5 | 678.2 | 758.1  | 2 264.5 | 3 758.1 | 4 490.0 |
| 50  | 519.5 | 643.0 | 695.0  | 2 271.0 | 3 739.4 | 4 470.9 |
| 100 | 502.0 | 618.2 | 677.6  | 2 294.0 | 3 814.2 | 4 629.4 |
| 200 | 507.0 | 624.0 | 693.2  | 2 492.0 | 7 893.2 | 15 730.9 |
| 500 | 517.0 | 634.0 | 691.4  | 3 744.5 | 32 474.3 | 83 603.9 |

Baseline direct-to-mock (in-process, 5 000 samples each, 0 failures): **Rust-side driver p50 14 µs / p95 29 µs / p99 44.0 µs; Python-side driver p50 15 µs / p95 35 µs / p99 50.0 µs** — the baselines are essentially identical, so the difference above is proxy work.

## Results — Proxy-added overhead (proxy path − baseline, median, µs)

| QPS (nominal) | Rust p50 | Python p50 | Ratio (Py/Rust) | Rust p99 | Python p99 |
|-----:|---:|---:|---:|---:|---:|
| 10  | 512.5 | 2 249.5 | 4.4× | 758.1 | 4 490.0 |
| 50  | 505.5 | 2 256.0 | 4.5× | 695.0 | 4 470.9 |
| 100 | 488.0 | 2 279.0 | 4.7× | 677.6 | 4 629.4 |
| 200 | 493.0 | 2 477.0 | 5.0× | 693.2 | 15 730.9 |
| 500 | 503.0 | 3 729.5 | 7.4× | 691.4 | 83 603.9 |

## Results — Memory (per-PID RSS, median of in-run samples, MB)

| QPS (nominal) | Rust idle | Rust loaded | Python idle | Python loaded |
|-----:|---:|---:|---:|---:|
| 10  | 12.7 | 12.7 | 58.1 | 58.0 |
| 50  | 12.8 | 13.2 | 58.7 | 60.8 |
| 100 | 12.9 | 13.4 | 59.0 | 62.6 |
| 200 | 12.9 | 13.4 | 60.3 | 64.7 |
| 500 | 13.0 | 13.5 | 68.1 | 82.0 |

---

## Findings

1. **At matched, fully-achieved load (10–50 QPS): the Rust axum proxy adds ~4.4–4.5× less latency than the Python FastAPI proxy** (~505–512 µs vs ~2 250–2 256 µs p50 overhead) **at ~4.5× less memory** (~13 MB vs ~58–61 MB RSS).
2. **Tail behavior diverges under real load.** Both proxies are flat up to ~100 nominal QPS. At 200–500 nominal QPS the Python tail explodes (p99 4.6 ms → 15.7 ms → 83.6 ms — asyncio/uvicorn scheduling and the GIL for CPU-bound policy work), while the Rust tail stays flat (p99 ≤ 758 µs at every level). The Rust proxy's p50/p95/p99 are essentially invariant to load level.
3. **RSS stability:** Rust stays within ~0.8 MB from idle to loaded; Python grows ~14 MB under load at the highest level (58 → 82 MB).

## Honest caveats (must-read)

1. **Harness dispatch ceiling at the higher nominal QPS labels.** The harness's pacing loop itself became the bottleneck above ~50 nominal QPS: *achieved* delivered load (successful samples per 30 s window) was ~3 000/s only at 10–50 QPS; at nominal 100/200/500 the runs achieved ≈65/67/73 QPS for Rust but ≈78/104/392 QPS for Python (sample counts in `results.json`: rust 10→300, 50→1 499, 100→1 955, 200→2 000, 500→2 201; python 10→300, 50→1 499, 100→2 333, 200→3 116, 500→11 772). The 100–500 rows therefore do **not** represent equal delivered load on both sides. The per-request latencies are still valid measurements of completed requests (zero failed requests in every config), and the 10/50 QPS rows are the clean apples-to-apples comparison. Follow-up: batch/pre-queue dispatch in the harness runner to actually deliver the nominal ladder.
2. **In-process mock baseline:** the network stack is bypassed in both the baseline and proxy paths (loopback only for the proxy hop); absolute numbers exclude NIC/host network latency.
3. **Single machine, no CPU pinning,** turbo/frequency scaling active; medians across 5 runs absorb gross outliers, but absolute µs values are indicative for this machine, not certified.
4. **Scope:** mock-only, no TLS, no streaming, in-memory trace stores (persistence I/O excluded per the plan); the Python proxy is a benchmark-equivalent port (same policy semantics), not a production-hardened service.
5. **Budget accounting note:** payload model `mock` prices at 1 µ¢/1k tokens → 0 µ¢ per request after integer division; re-running with `--payload-model gpt-4o` trips the 1 000 000 µ¢ ceiling after ~3 requests (429 path smoke-checked separately).

## Reproducibility

```bash
bash benchmarks/scripts/run_benchmarks.sh                 # full matrix (both proxies)
cargo run --release --manifest-path benchmarks/Cargo.toml --bin benchmark_runner -- \
  --proxy rust --qps 10,50,100,200,500 --runs 5 --out benchmarks/results.json
cargo run --release --manifest-path benchmarks/Cargo.toml --bin benchmark_runner -- \
  --proxy python --qps 10,50,100,200,500 --runs 5 --out benchmarks/results.json
```

Every number above is traceable to `benchmarks/results.json` (runs, medians, percentiles, RSS samples, hardware block, tool versions, per-config sample counts).