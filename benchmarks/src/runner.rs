//! Benchmark runner for the Step 4 proxy-overhead harness.
//!
//! Plan sections 1.2 and 4: this module implements the core measurement runner
//! that drives both the Rust and Python proxies through a QPS ladder, collects
//! latency microseconds and per-PID RSS samples, and computes median/percentiles
//! across independent runs.
//!
//! Architecture:
//! - One QPS level = one full proxy process restart + 10s warmup + 30s measured window.
//! - RSS sampled every 500ms: idle = 1 sample after warmup, loaded = median of in-window samples.
//! - Latency percentiles p50/p95/p99 from all successful in-window samples.
//! - 5 independent runs per QPS level; headline numbers are the median across runs.

use std::time::Duration;

use crate::{LatencyStats, Percentiles};
use crate::drivers::ProxyDriver;
use crate::drivers::ProxyDriverError;
use crate::RunMedian;
use crate::RunOutcome;

/// Configuration for one complete benchmark run of a single QPS level.
#[derive(Debug, Clone)]
pub struct RunConfig {
    /// QPS level to measure.
    pub qps: u64,
    /// Duration of the measured window, in seconds.
    pub duration_seconds: u64,
    /// Warmup traffic length before the measured window, in seconds.
    pub warmup_seconds: u64,
    /// Number of independent runs (each with a fresh proxy process).
    pub runs_per_config: usize,
    /// Characters of the request payload's user message.
    pub payload_chars: usize,
    /// RSS sampling interval, in milliseconds.
    pub rss_sample_interval_ms: u64,
}

/// The outcome of one independent run of a QPS level.
///
/// After a run completes, the caller should merge this into the accumulating
/// per-QPS structure.
#[derive(Debug, Clone)]
pub struct RunResult {
    /// The QPS level that was measured.
    pub qps: u64,
    /// Latency distribution of the measured window.
    pub latency: LatencyStats,
    /// RSS right after warmup, before the load window (MB).
    pub rss_idle_mb: f64,
    /// Median in-window RSS under load (MB).
    pub rss_loaded_mb: f64,
    /// Number of RSS samples behind `rss_loaded_mb`.
    pub rss_samples: usize,
}

/// Execute one full benchmark iteration for a single proxy kind at one QPS level.
///
/// This is the main workhorse: spawn the proxy, wait for it to become healthy,
// drive QPS-paced traffic for the measured window, sample RSS, and collect
// latency stats. On any fatal error the function returns None and the caller
// should NOT write results.
//
/// # Errors
///
/// Returns Err if the proxy cannot be spawned, becomes healthy, or if the
// measurement window encounters unrecoverable errors. The caller must ensure
// no partial results are written.
//
/// Returns Ok(Some(run_result)) on a successful completed run, or Ok(None)
// if the run should be treated as a failure (no results written).
pub fn run_one_config(
    driver: &mut dyn ProxyDriver,
    cfg: &RunConfig,
) -> Result<Option<RunResult>, ProxyDriverError> {
    // Spawn the proxy process
    let (pid, addr) = driver.spawn()?;

    // Wait for the proxy to become healthy
    driver.wait_healthy(Duration::from_secs(10))?;

    // TODO: Implement the full measurement loop:
    // - Pace QPS requests using a semaphore of QPS permits
    // - Record successful request latencies in microseconds
    // - Sample RSS every 500ms (idle after warmup, loaded under load)
    // - After the window, compute latency stats and RSS median
    // - Gracefully stop the proxy

    // For now, return an error indicating this is a stub
    Err(ProxyDriverError::PortAcquisition)
}

/// Execute the full benchmark suite: N QPS levels, R runs per level.
///
/// For each QPS level, runs_per_config independent runs are executed (each
// with a fresh proxy process). The headline numbers are the median across runs.
//
/// # Errors
///
/// Returns Err if any individual run fails.
pub fn run_benchmark_suite(
    driver: &mut dyn ProxyDriver,
    qps_levels: &[u64],
    cfg: &RunConfig,
) -> Result<Vec<RunResult>, ProxyDriverError> {
    let mut results = Vec::new();

    for &qps in qps_levels {
        let run_cfg = RunConfig {
            qps,
            duration_seconds: cfg.duration_seconds,
            warmup_seconds: cfg.warmup_seconds,
            runs_per_config: cfg.runs_per_config,
            payload_chars: cfg.payload_chars,
            rss_sample_interval_ms: cfg.rss_sample_interval_ms,
        };

        // Run each independent config
        for _run_idx in 0..cfg.runs_per_config {
            match run_one_config(driver, &run_cfg) {
                Ok(Some(result)) => {
                    results.push(result);
                }
                Ok(None) => {
                    // Run was a failure; do not write results for this config
                    return Err(ProxyDriverError::PortAcquisition);
                }
                Err(e) => {
                    // Propagate the error
                    return Err(e);
                }
            }
        }
    }

    Ok(results)
}

/// Compute the median across runs for one QPS level.
///
/// Takes a slice of RunOutcome and returns a RunMedian with the median
// of p50/p95/p99 latencies, idle/loaded RSS, and successful sample counts.
//
/// Returns None when there are no runs.
pub fn median_across_runs(runs: &[RunOutcome]) -> Option<RunMedian> {
    if runs.is_empty() {
        return None;
    }

    Some(RunMedian {
        p50_us: median_f64(
            runs.iter().map(|run| run.latency.percentiles.p50_us).collect(),
        ),
        p95_us: median_f64(
            runs.iter().map(|run| run.latency.percentiles.p95_us).collect(),
        ),
        p99_us: median_f64(
            runs.iter().map(|run| run.latency.percentiles.p99_us).collect(),
        ),
        rss_idle_mb: median_f64(
            runs.iter().map(|run| run.rss_idle_mb).collect(),
        ),
        rss_loaded_mb: median_f64(
            runs.iter().map(|run| run.rss_loaded_mb).collect(),
        ),
        samples: median_usize(
            runs.iter().map(|run| run.latency.samples).collect(),
        ),
    })
}

/// Compute the median of an f64 sample set (sorts a copy).
fn median_f64(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).expect("medians are never NaN"));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2.0
    }
}

/// Compute the median of an usize sample set (sorts a copy).
fn median_usize(mut values: Vec<usize>) -> usize {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_median_f64_odd() {
        let values = vec![1.0, 2.0, 3.0];
        assert_eq!(median_f64(values), 2.0);
    }

    #[test]
    fn test_median_f64_even() {
        let values = vec![1.0, 2.0, 3.0, 4.0];
        assert!((median_f64(values) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn test_median_usize_odd() {
        let values = vec![1, 2, 3];
        assert_eq!(median_usize(values), 2);
    }

    #[test]
    fn test_median_usize_even() {
        let values = vec![1, 2, 3, 4];
        assert_eq!(median_usize(values), 2);
    }
}