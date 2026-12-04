//! Benchmark runner CLI for the Step 4 proxy-overhead harness.
//!
//! Usage:
//!   benchmark_runner --proxy rust|python --qps 10,50,100,200,500 --runs 5 --out results.json
//!   benchmark_runner --dry-run --proxy rust --qps 10,100 --runs 2 --out results.json
//!
//! The CLI drives the full benchmark harness: it spawns the appropriate proxy
//! (Rust axum or Python FastAPI), runs the measurement suite across QPS levels,
//! measures the in-process direct-to-mock baseline, and writes results.json
//! ONLY on a completed run.
//!
//! Hard invariants (plan section 4):
//! - The harness produces real measurements or writes nothing and exits non-zero.
//! - Every number in results.json comes from a completed run of this binary.
//! - If any run fails, the artifact is left unchanged and the process exits non-zero.

use std::collections::BTreeMap;
use std::path::Path;
use std::process;

use anyhow::{anyhow, Context, Result};
use serde_json::json;
use trace_vault_benchmarks::drivers::{ProxyDriver, PythonDriver, RustDriver};
use trace_vault_benchmarks::mock_client::MockClient;
use trace_vault_benchmarks::runner::{run_benchmark_suite, RunConfig, RunResult};
use trace_vault_benchmarks::{
    load_or_init_document, merge_results, write_json_atomic, BenchmarkConfig, LatencyStats,
    MergeRequest, Percentiles, ProxyKind, ProxyRunResult, QpsResult, RunMedian, RunOutcome,
};

/// Default number of in-process direct-to-mock baseline samples.
const DEFAULT_BASELINE_SAMPLES: usize = 5_000;

fn main() {
    if let Err(error) = run() {
        eprintln!("benchmark_runner: {error:#}");
        process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    let mut proxy_kind_str: Option<String> = None;
    let mut qps_levels: Option<Vec<u64>> = None;
    let mut runs: Option<usize> = None;
    let mut out_path: Option<String> = None;
    let mut baseline_samples: usize = DEFAULT_BASELINE_SAMPLES;
    let mut dry_run = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--proxy" => {
                i += 1;
                if i < args.len() {
                    proxy_kind_str = Some(args[i].clone());
                }
            }
            "--qps" => {
                i += 1;
                if i < args.len() {
                    let levels: Vec<u64> = args[i]
                        .split(',')
                        .filter_map(|s| s.trim().parse::<u64>().ok())
                        .collect();
                    if !levels.is_empty() {
                        qps_levels = Some(levels);
                    }
                }
            }
            "--runs" => {
                i += 1;
                if i < args.len() {
                    if let Ok(count) = args[i].parse::<usize>() {
                        runs = Some(count);
                    }
                }
            }
            "--out" => {
                i += 1;
                if i < args.len() {
                    out_path = Some(args[i].clone());
                }
            }
            "--baseline-samples" => {
                i += 1;
                if i < args.len() {
                    if let Ok(count) = args[i].parse::<usize>() {
                        baseline_samples = count;
                    }
                }
            }
            "--dry-run" => dry_run = true,
            _ => {}
        }
        i += 1;
    }

    let proxy = match proxy_kind_str.as_deref() {
        Some("rust") | Some("rs") => ProxyKind::Rust,
        Some("python") | Some("py") => ProxyKind::Python,
        Some(other) => {
            eprintln!("Unknown proxy kind: {other} (expected rust|python)");
            process::exit(1);
        }
        None => {
            eprintln!("Missing --proxy flag (rust|python)");
            process::exit(1);
        }
    };

    let qps = match qps_levels {
        Some(levels) => levels,
        None => {
            eprintln!("Missing --qps flag (e.g. --qps 10,50,100,200,500)");
            process::exit(1);
        }
    };

    let run_count = runs.unwrap_or(5);
    let cfg = BenchmarkConfig {
        qps_levels: qps,
        runs_per_config: run_count,
        ..Default::default()
    }
    .sanitized();
    cfg.validate()
        .context("invalid benchmark configuration; refusing to measure")?;

    if dry_run {
        println!("[benchmark_runner] DRY RUN - no services started, nothing measured.");
        println!("  proxy            : {}", proxy.as_str());
        println!("  qps levels       : {:?}", cfg.qps_levels);
        println!("  runs per config  : {}", cfg.runs_per_config);
        println!("  warmup seconds   : {}", cfg.warmup_seconds);
        println!("  window seconds   : {}", cfg.duration_seconds);
        println!("  baseline samples : {baseline_samples} (in-process direct-to-mock)");
        match &out_path {
            Some(path) => println!("  output           : {path}"),
            None => println!("  output           : (none; --out required for a real run)"),
        }
        return Ok(());
    }

    let out = out_path
        .ok_or_else(|| anyhow!("missing --out flag; a real run requires an output path"))?;

    // In-process direct-to-mock baseline: the same deterministic mock the proxies
    // call, without any proxy hop (plan section 1.1/3.5).
    let mock = MockClient::new();
    let payload = MockClient::payload(&cfg.payload_model, cfg.payload_chars);
    let baseline_samples_us: Vec<u64> = (0..baseline_samples)
        .map(|_| mock.timed_respond(&payload).1)
        .collect();
    let baseline_stats = LatencyStats::from_samples(&baseline_samples_us, 0)
        .ok_or_else(|| anyhow!("baseline produced no samples"))?;

    // Spawn the proxy under test and run the suite; any failure exits non-zero
    // with NO results written (hard invariant).
    let mut driver: Box<dyn ProxyDriver> = match proxy {
        ProxyKind::Rust => Box::new(RustDriver::new()),
        ProxyKind::Python => Box::new(PythonDriver::new()),
    };
    let run_cfg = RunConfig {
        qps: 0,
        duration_seconds: cfg.duration_seconds,
        warmup_seconds: cfg.warmup_seconds,
        runs_per_config: cfg.runs_per_config,
        payload_chars: cfg.payload_chars,
        rss_sample_interval_ms: cfg.rss_sample_interval_ms,
    };
    let run_results: Vec<RunResult> =
        run_benchmark_suite(driver.as_mut(), &cfg.qps_levels, &run_cfg)
            .map_err(|e| anyhow!("benchmark suite failed: {e:?}"))?;

    // Assemble per-QPS outcomes: median across runs is the headline; overhead is
    // the median path minus the same-config baseline path (plan section 1.2).
    let mut by_qps: BTreeMap<u64, QpsResult> = BTreeMap::new();
    for qps in &cfg.qps_levels {
        let outcomes: Vec<RunOutcome> = run_results
            .iter()
            .filter(|r| r.qps == *qps)
            .enumerate()
            .map(|(idx, r)| RunOutcome {
                run: idx + 1,
                latency: r.latency.clone(),
                rss_idle_mb: r.rss_idle_mb,
                rss_loaded_mb: r.rss_loaded_mb,
                rss_samples: r.rss_samples,
            })
            .collect();
        let median = RunMedian::from_runs(&outcomes)
            .ok_or_else(|| anyhow!("no completed runs recorded for qps {qps}; writing nothing"))?;
        let overhead = Percentiles {
            p50_us: median.p50_us,
            p95_us: median.p95_us,
            p99_us: median.p99_us,
        }
        .subtract(&baseline_stats.percentiles);
        by_qps.insert(
            *qps,
            QpsResult {
                qps: *qps,
                runs: outcomes,
                median,
                overhead_us: overhead,
            },
        );
    }

    let result = ProxyRunResult {
        proxy,
        status: "measured".to_string(),
        baseline_direct_mock_us: baseline_stats,
        by_qps,
    };

    // Write the document (atomic); merge into an existing document only when it
    // carries the same benchmark_config, otherwise start fresh (plan section 4).
    let proxy_meta = json!({
        "name": format!("trace-vault-proxy-{}", proxy.as_str()),
        "driver": "benchmark_runner",
        "build_profile": "release",
    });
    let caveats = vec![
        "in-process direct-to-mock baseline; the network stack is bypassed in both paths"
            .to_string(),
        "single machine, no CPU pinning; medians across runs absorb outliers".to_string(),
    ];
    let mut document = load_or_init_document(Path::new(&out), &cfg, "python")?;
    merge_results(
        &mut document,
        &MergeRequest {
            cfg: &cfg,
            proxy,
            proxy_meta,
            result: &result,
            caveats,
            python_executable: "python",
        },
    )?;
    write_json_atomic(Path::new(&out), &document)?;

    println!(
        "[benchmark_runner] proxy={} qps={:?} runs={} baseline_samples={} -> {}",
        proxy.as_str(),
        cfg.qps_levels,
        cfg.runs_per_config,
        baseline_samples_us.len(),
        out
    );
    Ok(())
}
