// This is a copy of the failing test with debug output
use std::time::Duration;

#[test]
fn debug_run_median() {
    let runs: Vec<crate::RunOutcome> = (1..=5)
        .map(|run| {
            let latency = crate::LatencyStats::from_samples(&[(run as u64) * 10], 0).expect("one sample produces stats");
            eprintln!("Run {}: latency.percentiles.p50_us = {}", run, latency.percentiles.p50_us);
            crate::RunOutcome {
                run,
                latency,
                rss_idle_mb: run as f64,
                rss_loaded_mb: (run as f64) * 2.0,
                rss_samples: run as usize,
            }
        })
        .collect();
    
    let median = crate::RunMedian::from_runs(&runs).expect("five runs produce a median");
    eprintln!("median.p50_us = {}", median.p50_us);
    eprintln!("median.rss_idle_mb = {}", median.rss_idle_mb);
    eprintln!("median.rss_loaded_mb = {}", median.rss_loaded_mb);
    eprintln!("median.samples = {}", median.samples);
    
    assert!((median.p50_us - 30.0).abs() < 1e-9, "run 3 is the median");
    assert!((median.rss_idle_mb - 3.0).abs() < 1e-9);
    assert!((median.rss_loaded_mb - 6.0).abs() < 1e-9);
    assert_eq!(median.samples, 3);
}
