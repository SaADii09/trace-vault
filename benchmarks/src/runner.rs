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

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::time::interval;

use crate::drivers::ProxyDriver;
use crate::drivers::ProxyDriverError;
use crate::mock_client::MockClient;
use crate::rss_sampler::RssSampler;
use crate::LatencyStats;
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
    // Spawn the proxy process and wait for readiness.
    let (pid, addr) = driver.spawn()?;
    if let Err(error) = driver.wait_healthy(Duration::from_secs(30)) {
        let _ = driver.graceful_stop(Duration::from_secs(5));
        return Err(error);
    }

    // Measure inside a dedicated tokio runtime; any failure stops the proxy and
    // returns Err so the caller writes nothing.
    let measured = measure_window(driver.kind(), addr, cfg, pid);
    let stopped = driver.graceful_stop(Duration::from_secs(10));
    let measured = measured?;
    stopped?;
    Ok(Some(measured))
}

/// Drive `warmup + window` seconds of QPS-paced chat-completion traffic at the
/// proxy, recording in-window latencies and per-PID RSS samples.
fn measure_window(
    _kind: crate::ProxyKind,
    addr: std::net::SocketAddr,
    cfg: &RunConfig,
    pid: u32,
) -> Result<RunResult, ProxyDriverError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| ProxyDriverError::ProcessStart(format!("tokio runtime: {e}")))?;

    runtime.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| ProxyDriverError::ProcessStart(format!("http client: {e}")))?;
        let url = format!("http://{addr}/v1/chat/completions");
        let payload: Value = MockClient::payload("mock", cfg.payload_chars);

        let latencies = Arc::new(std::sync::Mutex::new(Vec::<u64>::new()));
        let failures = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let rss_samples = Arc::new(std::sync::Mutex::new(Vec::<(u64, u64)>::new()));

        // RSS sampler thread: (elapsed_ms, rss_bytes) tagged samples.
        let sampler_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let rss_samples = Arc::clone(&rss_samples);
            let sampler_stop = Arc::clone(&sampler_stop);
            let interval_ms = cfg.rss_sample_interval_ms;
            let started = std::time::Instant::now();
            std::thread::spawn(move || {
                let mut sampler = match RssSampler::new() {
                    Ok(sampler) => sampler,
                    Err(_) => return,
                };
                while !sampler_stop.load(std::sync::atomic::Ordering::Relaxed) {
                    if let Some(sample) = sampler.sample(pid) {
                        rss_samples
                            .lock()
                            .expect("rss sample mutex")
                            .push((sample.elapsed_ms, sample.rss_bytes));
                    }
                    std::thread::sleep(Duration::from_millis(interval_ms));
                }
                let _ = started; // samples carry their own elapsed_ms
            });
        }

        // Pacing: one permit per in-flight request, one dispatch per 1s/qps.
        let semaphore = Arc::new(Semaphore::new(cfg.qps.max(1) as usize));
        let warmup = Duration::from_secs(cfg.warmup_seconds);
        let window = Duration::from_secs(cfg.duration_seconds);
        let total = warmup + window;
        let started = std::time::Instant::now();
        let mut ticker = interval(Duration::from_secs_f64(1.0 / cfg.qps as f64));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        while started.elapsed() < total {
            ticker.tick().await;
            if started.elapsed() >= total {
                break;
            }
            let measuring = started.elapsed() >= warmup;
            let permit = match semaphore.clone().try_acquire_owned() {
                Ok(permit) => permit,
                Err(_) => continue, // system saturated; skip this slot
            };
            let client = client.clone();
            let url = url.clone();
            let payload = payload.clone();
            let latencies = Arc::clone(&latencies);
            let failures = Arc::clone(&failures);
            tokio::spawn(async move {
                let _permit = permit;
                let request_start = std::time::Instant::now();
                let outcome = client.post(&url).json(&payload).send().await;
                let elapsed_us = request_start.elapsed().as_micros() as u64;
                let ok = match outcome {
                    Ok(response) => response.status().is_success(),
                    Err(_) => false,
                };
                if ok && measuring {
                    latencies.lock().expect("latency mutex").push(elapsed_us);
                } else if !ok {
                    failures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }

        // Drain in-flight requests by acquiring every permit.
        let concurrency = cfg.qps.max(1) as usize;
        let _drain = Semaphore::acquire_many(&semaphore, concurrency as u32)
            .await
            .map(|g| g.forget());

        sampler_stop.store(true, std::sync::atomic::Ordering::Relaxed);

        let samples = latencies.lock().expect("latency mutex").clone();
        let failed = failures.load(std::sync::atomic::Ordering::Relaxed);
        let latency =
            LatencyStats::from_samples(&samples, failed).ok_or(ProxyDriverError::NotHealthy)?;

        // Idle RSS: the last samples before the load window; loaded: median of
        // all in-window samples.
        let tagged = rss_samples.lock().expect("rss mutex").clone();
        let warmup_ms = cfg.warmup_seconds * 1_000;
        let idle: Vec<u64> = tagged
            .iter()
            .filter(|(elapsed, _)| *elapsed < warmup_ms)
            .map(|(_, bytes)| *bytes)
            .collect();
        let loaded: Vec<u64> = tagged
            .iter()
            .filter(|(elapsed, _)| *elapsed >= warmup_ms)
            .map(|(_, bytes)| *bytes)
            .collect();
        let to_mb = |bytes: &[u64]| -> f64 {
            if bytes.is_empty() {
                return 0.0;
            }
            let mut sorted = bytes.to_vec();
            sorted.sort_unstable();
            let mid = sorted.len() / 2;
            let median = if sorted.len() % 2 == 1 {
                sorted[mid]
            } else {
                (sorted[mid - 1] + sorted[mid]) / 2
            };
            median as f64 / crate::MEGABYTE
        };
        let (rss_idle_mb, rss_loaded_mb, rss_samples_count) = if loaded.is_empty() {
            (to_mb(&idle), to_mb(&idle), idle.len())
        } else {
            let idle_tail: Vec<u64> = idle.iter().rev().take(4).copied().collect();
            (to_mb(&idle_tail), to_mb(&loaded), loaded.len())
        };

        Ok(RunResult {
            qps: cfg.qps,
            latency,
            rss_idle_mb,
            rss_loaded_mb,
            rss_samples: rss_samples_count,
        })
    })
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
            runs.iter()
                .map(|run| run.latency.percentiles.p50_us)
                .collect(),
        ),
        p95_us: median_f64(
            runs.iter()
                .map(|run| run.latency.percentiles.p95_us)
                .collect(),
        ),
        p99_us: median_f64(
            runs.iter()
                .map(|run| run.latency.percentiles.p99_us)
                .collect(),
        ),
        rss_idle_mb: median_f64(runs.iter().map(|run| run.rss_idle_mb).collect()),
        rss_loaded_mb: median_f64(runs.iter().map(|run| run.rss_loaded_mb).collect()),
        samples: median_usize(runs.iter().map(|run| run.latency.samples).collect()),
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
