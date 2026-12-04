//! Cross-platform per-PID RSS sampling for the Step 4 harness.
//!
//! Plan sections 1.4 and 3: RSS is sampled **every 500 ms** and only for the
//! proxy process the harness itself spawned (never for the whole tree, so the
//! numbers stay comparable between the Rust and Python proxies). `sysinfo`
//! provides the cross-platform binding: on Linux/macOS it reads the resident
//! set size from the kernel, on Windows it reads the working set.
//!
//! The sampler keeps one [`sysinfo::System`] handle alive and issues a
//! *targeted* refresh for a single PID on every sample, so a 500 ms cadence
//! never pays for a full process-table walk.

use std::time::Instant;

use anyhow::{Context, Result};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::RssSample;

/// Samples the resident set size of one process at a time.
pub struct RssSampler {
    system: System,
    /// When this sampler was created; samples report elapsed time since then.
    started: Instant,
}

impl RssSampler {
    /// Create a sampler and prime the process table once so a targeted
    /// refresh can find a freshly spawned child process.
    pub fn new() -> Result<Self> {
        let mut system = System::new().context("initializing sysinfo system handle")?;
        // One full pass: a targeted refresh of an unknown PID does not add
        // the process to the table on every platform.
        system.refresh_processes(ProcessesToUpdate::All, true);
        Ok(Self {
            system,
            started: Instant::now(),
        })
    }

    /// RSS of `pid` in bytes, or `None` when the process is not visible
    /// (already exited, or never existed).
    pub fn sample(&mut self, pid: u32) -> Option<RssSample> {
        let target = Pid::from_u32(pid);
        let refreshed = self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[target]),
            true,
            ProcessRefreshKind::nothing().with_memory(),
        );
        if refreshed == 0 {
            return None;
        }
        let process = self.system.process(target)?;
        Some(RssSample {
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            rss_bytes: process.memory(),
        })
    }

    /// RSS of the harness process itself (used by the unit tests to prove
    /// the sampling path works on the current platform).
    pub fn sample_self(&mut self) -> Option<RssSample> {
        let pid = sysinfo::get_current_pid().ok()?;
        self.sample(pid.as_u32())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_the_current_process() {
        let mut sampler = RssSampler::new().expect("sysinfo sampler initializes");
        let sample = sampler
            .sample_self()
            .expect("the harness process must be visible to sysinfo");
        assert!(
            sample.rss_bytes > 0,
            "a live process always has a non-zero resident set: {:?}",
            sample
        );
        assert!(
            sample.rss_mb() > 0.0,
            "the MB conversion must stay positive: {}",
            sample.rss_mb()
        );
    }

    #[test]
    fn missing_pid_samples_as_none() {
        let mut sampler = RssSampler::new().expect("sysinfo sampler initializes");
        // u32::MAX is outside the valid PID range on Linux and is not a live
        // Windows process id, so the sampler must report "not visible".
        assert!(
            sampler.sample(u32::MAX).is_none(),
            "a non-existent PID must not fabricate an RSS sample"
        );
    }

    #[test]
    fn repeated_samples_of_the_same_process_stay_positive() {
        let mut sampler = RssSampler::new().expect("sysinfo sampler initializes");
        let pid = std::process::id();
        let mut seen = 0;
        for _ in 0..3 {
            if let Some(sample) = sampler.sample(pid) {
                assert!(sample.rss_bytes > 0, "RSS must stay positive: {sample:?}");
                seen += 1;
            }
        }
        assert_eq!(seen, 3, "every sample of a live process must succeed");
    }
}
