//! `cargo bench` compatible wrapper for the Step 4 proxy-overhead harness.
//!
//! The crate configures this bench with `harness = false`, so this file is a
//! plain `main`. It adapts the custom async measurement runner into something
//! `cargo bench` can invoke: it measures ONE QPS level against the Rust proxy
//! (the Python side is driven by `benchmark_runner --proxy python`).
//!
//! Usage:
//!   cargo bench --bench proxy_overhead -- 100          # measure at 100 QPS
//!   cargo bench --bench proxy_overhead -- --dry-run    # print the plan, run nothing

use trace_vault_benchmarks::drivers::RustDriver;
use trace_vault_benchmarks::runner::{run_benchmark_suite, RunConfig};
use trace_vault_benchmarks::BenchmarkConfig;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut qps: u64 = 100;
    let mut dry_run = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            other => {
                if let Ok(parsed) = other.parse::<u64>() {
                    qps = parsed;
                }
            }
        }
    }

    let cfg = BenchmarkConfig::default();
    if let Err(error) = cfg.validate() {
        eprintln!("invalid benchmark config: {error:#}");
        std::process::exit(1);
    }

    if dry_run {
        println!("[proxy_overhead bench] DRY RUN - nothing measured");
        println!("  proxy : rust (RustDriver)");
        println!("  qps   : {qps}");
        println!(
            "  window: {}s warmup + {}s measured x {} runs",
            cfg.warmup_seconds, cfg.duration_seconds, cfg.runs_per_config
        );
        return;
    }

    let run_cfg = RunConfig {
        qps,
        duration_seconds: cfg.duration_seconds,
        warmup_seconds: cfg.warmup_seconds,
        runs_per_config: cfg.runs_per_config,
        payload_chars: cfg.payload_chars,
        rss_sample_interval_ms: cfg.rss_sample_interval_ms,
    };

    let mut driver = RustDriver::new();
    match run_benchmark_suite(&mut driver, &[qps], &run_cfg) {
        Ok(results) => {
            let p50: Vec<f64> = results
                .iter()
                .map(|r| r.latency.percentiles.p50_us)
                .collect();
            println!(
                "[proxy_overhead bench] qps={qps} runs={} p50_us={p50:?}",
                results.len()
            );
        }
        Err(error) => {
            eprintln!("benchmark suite failed: {error:#}");
            std::process::exit(1);
        }
    }
}
