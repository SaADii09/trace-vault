//! Proxy overhead benchmarks (Step 1 scaffold stub).
//!
//! Purpose (Step 4 of STEPS.md): measure the added p50/p95/p99 latency of the
//! Rust proxy (`services/proxy-rs`) versus an equivalent Python FastAPI proxy,
//! both driving the deterministic local mock upstream (`CHRONOS_MOCK_UPSTREAM=true`)
//! so every measurement request is local and free.
//!
//! This file is the Step 1 scaffold: it fixes the criterion main pattern and
//! the environment-driven configuration so `cargo bench` compiles from the
//! start. The real measurement bodies are implemented in Step 4.
//!
//! Configuration (read from the environment; see root `.env.example`):
//! - `MOCK_UPSTREAM_URL`           - target endpoint (default `http://127.0.0.1:8080`)
//! - `BENCHMARK_ITERATIONS`        - measured iterations per bench (default 100)
//! - `BENCHMARK_WARMUP_ITERATIONS` - warm-up requests per bench (default 10)

use std::env;
use std::time::Duration;

use criterion::{Criterion, Throughput};
use reqwest::Client;

const DEFAULT_MOCK_UPSTREAM_URL: &str = "http://127.0.0.1:8080";
const DEFAULT_ITERATIONS: u64 = 100;
const DEFAULT_WARMUP_ITERATIONS: u64 = 10;

/// Reads a string env var, falling back to `default` when unset.
fn env_var_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

/// Reads a u64 env var, falling back to `default` when unset or unparsable.
fn env_u64_or(key: &str, default: u64) -> u64 {
    env::var(key)
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(default)
}

/// Stub bench group. Step 4 replaces the body with the real measurement:
/// async reqwest POSTs through the Rust proxy versus the Python proxy,
/// both against the local mock upstream.
fn bench_proxy_overhead(c: &mut Criterion) {
    let mock_upstream_url = env_var_or("MOCK_UPSTREAM_URL", DEFAULT_MOCK_UPSTREAM_URL);
    let iterations = env_u64_or("BENCHMARK_ITERATIONS", DEFAULT_ITERATIONS);
    let warmup_iterations = env_u64_or("BENCHMARK_WARMUP_ITERATIONS", DEFAULT_WARMUP_ITERATIONS);

    let mut group = c.benchmark_group("proxy_overhead");
    group.throughput(Throughput::Elements(iterations));
    group.sample_size(10);

    group.bench_function("mock_upstream_roundtrip_stub", |b| {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("failed to build reqwest client");
        let url = mock_upstream_url.clone();
        b.iter(|| {
            // Stub body: no HTTP request is issued yet (the tokio runtime and
            // the real request path are wired in Step 4). The captured values
            // keep the configuration visible and the loop allocation-free.
            let _ = (&client, &url, iterations, warmup_iterations);
        });
    });

    group.finish();
}

fn main() {
    // Criterion standalone-main pattern: build the runner from the CLI args
    // that `cargo bench` forwards, execute the registered bench groups, then
    // emit the final summary report.
    let mut criterion = Criterion::default().configure_from_args();
    bench_proxy_overhead(&mut criterion);
    criterion.final_summary();
}
