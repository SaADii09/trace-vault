//! Criterion bench compatible wrapper for the Step 4 proxy-overhead harness.
//!
//! This is a thin wrapper that adapts the custom async runner (not Criterion)
//! into a format that `cargo bench` can invoke. It runs one QPS level using
//! the harness's `runner` module and returns the median latency/overhead numbers.
//!
//! cargo bench invokes this with: `cargo bench --bench proxy_overhead`
//! or: `cargo bencher run --bench proxy_overhead -- <args>`

use std::time::Duration;

use crate::{median_across_runs, proxy_kind::ProxyKind, percentiles::Percentiles, runners::RunConfig, runners::run_benchmark_suite};

/// Run one QPS level bench measurement and return the proxy overhead percentiles.
///
/// This is called by `cargo bench` for the `proxy_overhead` benchmark.
fn bench_one_qps(
    proxy: proxy_kind::ProxyKind,
    qps: u64,
) -> Result<proxy_kind::Percentiles, String> {
    let cfg = proxy_kind::BenchmarkConfig::default();
    if cfg.validate().is_err() {
        return Err("invalid config".to_string());
    }

    let run_cfg = runners::RunConfig {
        qps,
        duration_seconds: cfg.duration_seconds,
        warmup_seconds: cfg.warmup_seconds,
        runs_per_config: cfg.runs_per_config,
        payload_chars: cfg.payload_chars,
        rss_sample_interval_ms: cfg.rss_sample_interval_ms,
    };

    // Use Rust driver for the proxy
    use crate::drivers::RustDriver;
    let mut driver = RustDriver::new();

    let results = runners::run_benchmark_suite(&mut driver, &[qps], &run_cfg)
        .map_err(|e| format!("benchmark suite failed: {e}"))?;

    if results.is_empty() {
        return Err("no results".to_string());
    }

    // Compute median across runs
    let median = median_across_runs(&results)
        .ok_or_else(|| "no median".to_string())?;

    // Return p50/p95/p99 in microseconds
    Ok(Percentiles {
        p50_us: median.p50_us,
        p95_us: median.p95_us,
        p99_us: median.p99_us,
    })
}

/// Criterion bench entry point.
///
/// This function is called by `cargo bench` for the `proxy_overhead` benchmark.
#[cfg(feature = "criterion_bench")]
fn criterion_bench(c: &mut criterion::Criterion) {
    let proxy = proxy_kind::ProxyKind::Rust;
    let qps_levels = vec![10, 50, 100, 200, 500];

    for &qps in &qps_levels {
        let p = bench_one_qps(proxy, qps);
        c.bench_function(format!("qps_{}", qps).as_str(), |b| {
            b.iter(|| {
                // Just re-run the bench for Criterion warmup/measurement
                let _ = bench_one_qps(proxy, qps);
            })
        });
    }
}

/// Main entry when running via `cargo bencher`.
#[cfg(feature = "criterion_bench")]
fn main() {
    use criterion::{criterion_main, AxisScale};

    let proxy = proxy_kind::ProxyKind::Rust;
    let qps_levels = vec![10, 50, 100, 200, 500];

    let mut criterion = criterion::Criterion::default()
        .measurement_time(Duration::from_secs(30))
        .sample_size(5);

    for &qps in &qps_levels {
        let p = bench_one_qps(proxy, qps);
        criterion.throughput(criterion::Throughput::qps(*qps as f64));
        criterion.plot_size(800, 600);
    }

    criterion_main(|| {
        for &qps in &qps_levels {
            let _ = bench_one_qps(proxy, qps);
        }
    });
}

#[cfg(not(feature = "criterion_bench"))]
fn main() {
    // When run without the criterion feature, just print usage
    eprintln!("This benchmark requires the criterion feature flag");
    eprintln!("Usage: cargo bench --bench proxy_overhead");
}