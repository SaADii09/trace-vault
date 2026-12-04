//! Distribution statistics for the Step 4 benchmark harness.
//!
//! Plan section 1.3 requires a **custom** percentile computation rather than
//! Criterion: the harness reports the full latency distribution of thousands
//! of HTTP samples taken under sustained load, not a statistical estimate of
//! a microbenchmark mean.
//!
//! Percentiles use the "linear interpolation between closest ranks" method
//! (the numpy `linear` default) over an **ascending-sorted** slice:
//!
//! ```text
//! rank = (p / 100) * (n - 1)
//! value = sorted[floor(rank)] + frac(rank) * (sorted[ceil(rank)] - sorted[floor(rank)])
//! ```
//!
//! Every function is deterministic and unit-tested against known inputs so a
//! statistics bug can never silently fabricate a headline number.

/// Percentile `p` (0..=100) of an ascending-sorted slice.
///
/// Returns `None` for an empty slice or a non-finite percentile. Percentiles
/// outside 0..=100 are clamped to the nearest bound instead of panicking.
/// The input order is trusted (documented contract): callers sort first —
/// see [`crate::LatencyStats::from_samples`].
pub fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() || !p.is_finite() {
        return None;
    }
    let percentile = p.clamp(0.0, 100.0);
    if sorted.len() == 1 {
        return Some(sorted[0]);
    }

    let rank = (percentile / 100.0) * (sorted.len() - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    if lower == upper {
        return Some(sorted[lower]);
    }
    let fraction = rank - lower as f64;
    Some(sorted[lower] + fraction * (sorted[upper] - sorted[lower]))
}

/// Median of an unsorted slice (sorts an internal copy).
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("latency floats are never NaN"));
    percentile(&sorted, 50.0)
}

/// Arithmetic mean; `None` for an empty slice.
pub fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(values.iter().sum::<f64>() / values.len() as f64)
}

/// Population standard deviation (divide by `n`); `None` for an empty slice.
///
/// With thousands of samples per window the population/sample distinction is
/// far below the run-to-run noise the 5-run median already absorbs; the
/// population form is the simpler, dependency-free choice.
pub fn population_stddev(values: &[f64]) -> Option<f64> {
    let count = values.len();
    if count == 0 {
        return None;
    }
    let mean = mean(values)?;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / count as f64;
    Some(variance.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Assertion tolerance: percentile interpolation over f64 introduces
    /// representation error well below one nanosecond of latency.
    const EPSILON: f64 = 1e-9;

    fn assert_close(actual: f64, expected: f64, what: &str) {
        assert!(
            (actual - expected).abs() < EPSILON,
            "{what}: expected {expected}, got {actual}"
        );
    }

    fn ascending_one_to_hundred() -> Vec<f64> {
        (1..=100).map(|value| value as f64).collect()
    }

    #[test]
    fn percentile_known_inputs_one_to_hundred() {
        let sorted = ascending_one_to_hundred();
        assert_close(
            percentile(&sorted, 50.0).expect("p50"),
            50.5,
            "p50 of 1..=100",
        );
        assert_close(
            percentile(&sorted, 95.0).expect("p95"),
            95.05,
            "p95 of 1..=100",
        );
        assert_close(
            percentile(&sorted, 99.0).expect("p99"),
            99.01,
            "p99 of 1..=100",
        );
    }

    #[test]
    fn percentile_known_inputs_small_slice() {
        let sorted = [10.0, 20.0, 30.0, 40.0];
        // rank = p/100 * 3 -> p50 interpolates 20|30, p95 sits near 38.5.
        assert_close(
            percentile(&sorted, 50.0).expect("p50"),
            25.0,
            "p50 of 4 values",
        );
        assert_close(
            percentile(&sorted, 95.0).expect("p95"),
            38.5,
            "p95 of 4 values",
        );
        assert_close(
            percentile(&sorted, 99.0).expect("p99"),
            39.7,
            "p99 of 4 values",
        );
    }

    #[test]
    fn percentile_known_inputs_five_samples() {
        // The canonical latency case: 5 single-microsecond samples.
        let sorted = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_close(
            percentile(&sorted, 50.0).expect("p50"),
            3.0,
            "p50 of 5 values",
        );
        assert_close(
            percentile(&sorted, 95.0).expect("p95"),
            4.8,
            "p95 of 5 values",
        );
        assert_close(
            percentile(&sorted, 99.0).expect("p99"),
            4.96,
            "p99 of 5 values",
        );
    }

    #[test]
    fn percentile_single_element_is_constant() {
        let sorted = [42.0];
        for p in [0.0, 1.0, 25.0, 50.0, 90.0, 99.0, 100.0] {
            assert_close(
                percentile(&sorted, p).expect("single element"),
                42.0,
                "p of [42]",
            );
        }
    }

    #[test]
    fn percentile_empty_is_none() {
        assert!(
            percentile(&[], 50.0).is_none(),
            "no samples means no percentile"
        );
    }

    #[test]
    fn percentile_clamps_out_of_range_percentiles() {
        let sorted = [1.0, 2.0];
        assert_close(
            percentile(&sorted, 0.0).expect("p0"),
            1.0,
            "p0 is the minimum",
        );
        assert_close(
            percentile(&sorted, 100.0).expect("p100"),
            2.0,
            "p100 is the maximum",
        );
        assert_close(
            percentile(&sorted, -7.5).expect("negative clamps"),
            1.0,
            "negative p",
        );
        assert_close(
            percentile(&sorted, 250.0).expect("over-100 clamps"),
            2.0,
            "p > 100",
        );
        assert!(
            percentile(&[1.0, 2.0], f64::NAN).is_none(),
            "NaN percentile is rejected"
        );
    }

    #[test]
    fn percentile_requires_ascending_input() {
        // Documented contract: the caller sorts. A descending input is
        // interpolated as-is (never re-sorted) so a caller-side bug stays
        // visible in the numbers instead of being silently repaired.
        let sorted = [5.0, 1.0];
        assert_close(
            percentile(&sorted, 50.0).expect("p50"),
            3.0,
            "input order is trusted",
        );
    }

    #[test]
    fn median_known_inputs() {
        assert_close(
            median(&[1.0, 2.0, 3.0, 4.0, 5.0]).expect("odd"),
            3.0,
            "odd median",
        );
        assert_close(
            median(&[1.0, 2.0, 3.0, 4.0]).expect("even"),
            2.5,
            "even median averages",
        );
        assert_close(
            median(&[9.0, 1.0, 5.0]).expect("unsorted"),
            5.0,
            "median sorts its input",
        );
        assert!(median(&[]).is_none(), "empty has no median");
    }

    #[test]
    fn mean_known_inputs() {
        assert_close(
            mean(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]).expect("mean"),
            5.0,
            "mean",
        );
        assert_close(mean(&[7.0]).expect("single"), 7.0, "single value mean");
        assert!(mean(&[]).is_none(), "empty has no mean");
    }

    #[test]
    fn population_stddev_known_inputs() {
        // Classic textbook sample: variance 4, stddev 2.
        let values = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        assert_close(
            population_stddev(&values).expect("stddev"),
            2.0,
            "population stddev",
        );
        assert_close(
            population_stddev(&[3.0, 3.0, 3.0]).expect("constant"),
            0.0,
            "constant",
        );
        assert!(population_stddev(&[]).is_none(), "empty has no stddev");
    }
}
