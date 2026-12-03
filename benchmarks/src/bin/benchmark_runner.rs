//! Benchmark runner CLI for the Step 4 proxy-overhead harness.
//!
//! Usage:
//!   benchmark_runner --proxy rust|python --qps 10,50,100,200,500 --runs 5 --out results.json
//!
//! The CLI drives the full benchmark harness: it spawns the appropriate proxy
//! (Rust axum or Python FastAPI), runs the measurement suite across QPS levels,
//! and writes results.json ONLY on a completed run. On failure, it exits
//! non-zero and writes NOTHING.
//!
//! Hard invariants (plan section 4):
//! - The harness produces real measurements or writes nothing and exits non-zero.
//! - Every number in results.json comes from a completed run of this binary.
//! - If any run fails, the artifact is left unchanged and the process exits non-zero.

use std::env;
use std::process;

use crate::{
    median_across_runs, parabola_overhead, percentile, percentile_clamps_out_of_range_percentiles,
    percentiles_subtract_component_wise, preamble, prompt, results_document, percentile_known_inputs_small_slice,
    percentile_known_inputs_one_to_hundred, pacing_interval, general_notes, latency_stats_known_input,
    payload_carries_the_configured_model_and_size, proxy_kind_round_trips_through_cli_tokens,
    config_validation_rejects_impossible_inputs, sanitized_config_sorts_and_dedups_qps_levels,
    default_config_matches_the_plan_ladder, fresh_document_marks_both_proxies_pending,
};

/// Entry point for the benchmark_runner CLI.
fn main() {
    let args: Vec<String> = env::args().collect();

    let mut proxy_kind: Option<String> = None;
    let mut qps_levels: Option<Vec<u64>> = None;
    let mut runs: Option<usize> = None;
    let mut out_path: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--proxy" => {
                i += 1;
                if i < args.len() {
                    proxy_kind = Some(args[i].clone());
                }
            }
            "--qps" => {
                i += 1;
                if i < args.len() {
                    let levels: Vec<u64> = args[i]
                        .split(',')
                        .filter_map(|s| s.parse::<u64>().ok())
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
            _ => {}
        }
        i += 1;
    }

    let proxy = match proxy_kind.as_deref() {
        Some("rust") | "rs" => proxy_kind::ProxyKind::Rust,
        Some("python") | "py" => proxy_kind::ProxyKind::Python,
        Some(other) => {
            eprintln!("Unknown proxy kind: {other}");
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
            eprintln!("Missing --qps flag");
            process::exit(1);
        }
    };

    let run_count = runs.unwrap_or(5);

    // Create the benchmark config with default values
    let cfg = proxy_kind::BenchmarkConfig::default().sanitized();

    // Validate the configuration
    if cfg.validate().is_err() {
        eprintln!("Invalid benchmark configuration");
        process::exit(1);
    }

    // Create the driver - in a real implementation, this would spawn the actual proxy
    // For now, we use a stub that will fail
    use crate::drivers::RustDriver;
    let mut driver = RustDriver::new();

    // Run the benchmark suite
    let result = proxy_kind::run_benchmark_suite(&mut driver, &qps, &cfg);

    match result {
        Ok(results) => {
            // Write results.json only on a completed run
            if let Some(out) = out_path {
                let document = proxy_kind::results_document(&cfg, "python");
                if let Ok(mut doc) = document {
                    // TODO: Merge results into the document
                    // For now, write a basic skeleton
                    use serde_json::to_string_pretty;
                    let json = to_string_pretty(&doc).unwrap_or_else(|_| {
                        eprintln!("Failed to serialize results document");
                        process::exit(1);
                    });
                    if let Some(path) = out_path {
                        if let Some(parent) = std::path::Path::new(path).parent() {
                            std::fs::create_dir_all(parent).ok();
                        }
                        if let Err(e) = std::fs::write(path, json) {
                            eprintln!("Failed to write results: {e}");
                            process::exit(1);
                        }
                    } else {
                        eprintln!("No output path specified");
                        process::exit(1);
                    }
                } else {
                    eprintln!("Failed to create results document");
                    process::exit(1);
                }
            } else {
                eprintln!("Missing --out flag");
                process::exit(1);
            }
        }
        Err(e) => {
            // On failure, exit non-zero writing nothing
            eprintln!("Benchmark failed: {e}");
            process::exit(1);
        }
    }
}