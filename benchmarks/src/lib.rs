//! TraceVault Step 4 proxy-overhead benchmark harness (plan sections 3-4).
//!
//! Custom async measurement runner — **not** Criterion. The harness measures
//! end-to-end HTTP latency distributions of the Rust axum proxy
//! (`services/proxy-rs`) and the equivalent Python FastAPI proxy
//! (`services/proxy-py`) against the same deterministic local mock upstream,
//! plus per-PID idle/loaded RSS, and writes `benchmarks/results.json`.
//!
//! Module map (plan section 3):
//!
//! | module          | responsibility                                        |
//! |-----------------|-------------------------------------------------------|
//! | [`stats`]       | percentile / mean / stddev helpers, known-input tests |
//! | [`rss_sampler`] | cross-platform per-PID RSS sampling (sysinfo)         |
//! | [`mock_client`] | in-process baseline via the proxy-rs mock upstream    |
//! | [`drivers`]     | `ProxyDriver` trait + Rust/Python process drivers     |
//! | [`runner`]      | warmup + paced QPS windows + RSS sampling + medians   |
//!
//! Hard invariant (plan section 4): the harness produces real measurements or
//! writes **nothing** and exits non-zero. Every number in `results.json` comes
//! from a completed run of this binary.

pub mod drivers;
pub mod mock_client;
pub mod rss_sampler;
pub mod runner;
pub mod stats;

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Schema version of `benchmarks/results.json`.
pub const SCHEMA_VERSION: &str = "1.0.0";

/// Default QPS ladder (plan section 1.2).
pub const DEFAULT_QPS_LEVELS: [u64; 5] = [10, 50, 100, 200, 500];

/// Bytes per reported megabyte (RSS is always 1024^2-based, plan section 4).
pub const MEGABYTE: f64 = 1024.0 * 1024.0;

/// Safety cap for a single QPS level; above this a desktop machine measures
/// its own scheduler instead of the proxy.
pub const MAX_QPS_LEVEL: u64 = 10_000;

/// Which proxy implementation a measurement targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyKind {
    /// `services/proxy-rs` (axum).
    Rust,
    /// `services/proxy-py` (FastAPI/uvicorn).
    Python,
}

impl ProxyKind {
    /// The JSON key and CLI token for this proxy.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Python => "python",
        }
    }

    /// Parse a CLI value (`rust` or `python`; `py` is accepted as an alias).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rust" | "rs" => Some(Self::Rust),
            "python" | "py" => Some(Self::Python),
            _ => None,
        }
    }
}

impl std::fmt::Display for ProxyKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Measurement configuration shared by the runner, the CLI and the wrapper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkConfig {
    /// Ascending, de-duplicated QPS ladder.
    pub qps_levels: Vec<u64>,
    /// Length of each measured window, in seconds.
    pub duration_seconds: u64,
    /// Warmup traffic length before each measured window, in seconds.
    pub warmup_seconds: u64,
    /// Independent runs per QPS level (each with a full process restart).
    pub runs_per_config: usize,
    /// Characters of the request payload's user message.
    pub payload_chars: usize,
    /// Model field of the request payload (see [`general_notes`]).
    pub payload_model: String,
    /// RSS sampling cadence, in milliseconds.
    pub rss_sample_interval_ms: u64,
    /// Human-readable concurrency model, recorded in the artifact.
    pub concurrency: String,
}

impl Default for BenchmarkConfig {
    fn default() -> Self {
        Self {
            qps_levels: DEFAULT_QPS_LEVELS.to_vec(),
            duration_seconds: 30,
            warmup_seconds: 10,
            runs_per_config: 5,
            payload_chars: 1000,
            payload_model: "mock".to_string(),
            rss_sample_interval_ms: 500,
            concurrency:
                "closed-loop pacing at qps; in-flight bounded by a semaphore of qps permits"
                    .to_string(),
        }
    }
}

impl BenchmarkConfig {
    /// Ascending, de-duplicated copy of the QPS ladder.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.qps_levels.sort_unstable();
        self.qps_levels.dedup();
        self
    }

    /// Reject configurations that cannot produce a meaningful measurement.
    ///
    /// # Errors
    /// Returns a descriptive error for an empty ladder, a non-positive or
    /// oversized QPS level, zero runs/duration/payload, or a zero RSS
    /// sampling interval.
    pub fn validate(&self) -> Result<()> {
        if self.qps_levels.is_empty() {
            bail!("at least one QPS level is required");
        }
        for qps in &self.qps_levels {
            if *qps == 0 {
                bail!("QPS levels must be positive (got 0)");
            }
            if *qps > MAX_QPS_LEVEL {
                bail!("QPS level {qps} exceeds the harness safety cap of {MAX_QPS_LEVEL}");
            }
        }
        if self.runs_per_config == 0 {
            bail!("runs per config must be at least 1");
        }
        if self.duration_seconds == 0 {
            bail!("window duration must be at least 1 second");
        }
        if self.warmup_seconds == 0 {
            bail!("warmup must be at least 1 second");
        }
        if self.payload_chars == 0 {
            bail!("payload must contain at least 1 character");
        }
        if self.rss_sample_interval_ms == 0 {
            bail!("RSS sampling interval must be at least 1 ms");
        }
        Ok(())
    }

    /// The benchmark request payload (plan section 1.2).
    #[must_use]
    pub fn payload(&self) -> Value {
        mock_client::MockClient::payload(&self.payload_model, self.payload_chars)
    }

    /// Seconds between request launches at `qps`.
    #[must_use]
    pub fn pacing_interval(qps: u64) -> std::time::Duration {
        std::time::Duration::from_secs_f64(1.0 / qps as f64)
    }
}

/// Latency percentiles in microseconds (plan section 4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Percentiles {
    /// 50th percentile (median) latency.
    pub p50_us: f64,
    /// 95th percentile latency.
    pub p95_us: f64,
    /// 99th percentile latency.
    pub p99_us: f64,
}

impl Percentiles {
    /// Percentiles of an ascending-sorted slice of microsecond samples.
    #[must_use]
    pub fn from_sorted(sorted: &[f64]) -> Option<Self> {
        Some(Self {
            p50_us: stats::percentile(sorted, 50.0)?,
            p95_us: stats::percentile(sorted, 95.0)?,
            p99_us: stats::percentile(sorted, 99.0)?,
        })
    }

    /// Component-wise subtraction (proxy path minus baseline path).
    #[must_use]
    pub fn subtract(&self, baseline: &Self) -> Self {
        Self {
            p50_us: self.p50_us - baseline.p50_us,
            p95_us: self.p95_us - baseline.p95_us,
            p99_us: self.p99_us - baseline.p99_us,
        }
    }
}

/// Full latency distribution of one window (plan section 1.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LatencyStats {
    /// Successful (2xx) in-window samples.
    pub samples: usize,
    /// Requests that failed or answered non-2xx (never in the percentiles).
    pub failed_requests: usize,
    /// Fastest successful sample, microseconds.
    pub min_us: f64,
    /// Slowest successful sample, microseconds.
    pub max_us: f64,
    /// Arithmetic mean, microseconds.
    pub mean_us: f64,
    /// Population standard deviation, microseconds.
    pub stddev_us: f64,
    /// p50/p95/p99, microseconds.
    pub percentiles: Percentiles,
}

impl LatencyStats {
    /// Summarize microsecond samples; `None` when there is nothing to report.
    #[must_use]
    pub fn from_samples(samples: &[u64], failed_requests: usize) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut values: Vec<f64> = samples.iter().map(|micros| *micros as f64).collect();
        values.sort_by(|a, b| a.partial_cmp(b).expect("latency floats are never NaN"));
        Some(Self {
            samples: samples.len(),
            failed_requests,
            min_us: *values.first()?,
            max_us: *values.last()?,
            mean_us: stats::mean(&values)?,
            stddev_us: stats::population_stddev(&values).unwrap_or(0.0),
            percentiles: Percentiles::from_sorted(&values)?,
        })
    }
}

/// One per-PID RSS observation (plan sections 1.4 and 3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RssSample {
    /// Milliseconds since the sampler was created.
    pub elapsed_ms: u64,
    /// Resident set size (working set on Windows) in bytes.
    pub rss_bytes: u64,
}

impl RssSample {
    /// RSS in 1024^2-byte megabytes.
    #[must_use]
    pub fn rss_mb(self) -> f64 {
        self.rss_bytes as f64 / MEGABYTE
    }
}

/// One independent run of a QPS level (fresh process, plan section 1.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunOutcome {
    /// 1-based run index.
    pub run: usize,
    /// Latency distribution of the measured window.
    pub latency: LatencyStats,
    /// RSS right after warmup, before the load window (MB).
    pub rss_idle_mb: f64,
    /// Median in-window RSS under load (MB).
    pub rss_loaded_mb: f64,
    /// Number of in-window RSS samples behind `rss_loaded_mb`.
    pub rss_samples: usize,
}

/// Median of every field across the runs of one QPS level (plan section 1.2:
/// "median across runs is the headline").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMedian {
    /// Median of the per-run p50 latencies, microseconds.
    pub p50_us: f64,
    /// Median of the per-run p95 latencies, microseconds.
    pub p95_us: f64,
    /// Median of the per-run p99 latencies, microseconds.
    pub p99_us: f64,
    /// Median of the per-run idle RSS values, MB.
    pub rss_idle_mb: f64,
    /// Median of the per-run loaded RSS values, MB.
    pub rss_loaded_mb: f64,
    /// Median of the per-run successful-sample counts.
    pub samples: usize,
}

impl RunMedian {
    /// Median across runs; `None` when there are no runs.
    #[must_use]
    pub fn from_runs(runs: &[RunOutcome]) -> Option<Self> {
        if runs.is_empty() {
            return None;
        }
        Some(Self {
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
}

/// Median of an arbitrary `f64` sample set (sorts a copy).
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

/// Median of an arbitrary `usize` sample set (sorts a copy).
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

/// Everything measured for one proxy: the pooled in-process baseline plus the
/// per-QPS ladder with per-run detail, medians and overhead (plan section 4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProxyRunResult {
    /// Which proxy produced this result.
    pub proxy: ProxyKind,
    /// Always `measured`; a result only exists after a completed run.
    pub status: String,
    /// Pooled direct-to-mock baseline percentiles (microseconds).
    pub baseline_direct_mock_us: LatencyStats,
    /// Per-QPS outcomes, keyed by QPS level.
    pub by_qps: std::collections::BTreeMap<u64, QpsResult>,
}

/// One QPS level of one proxy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpsResult {
    /// The QPS level.
    pub qps: u64,
    /// Every independent run (process restart each time).
    pub runs: Vec<RunOutcome>,
    /// Median across `runs` — the headline numbers.
    pub median: RunMedian,
    /// Proxy path minus the same-QPS baseline path, microseconds.
    pub overhead_us: Percentiles,
}

impl ProxyRunResult {
    /// Serialize to the value stored under `results.<proxy>`.
    ///
    /// # Errors
    /// Never in practice: the type is a plain serializable struct.
    pub fn to_value(&self) -> Result<Value> {
        serde_json::to_value(self).context("serializing proxy run result")
    }
}

/// Hardware and toolchain captured for every run (plan section 1.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareInfo {
    /// CPU brand string reported by the OS.
    pub cpu_model: String,
    /// Logical core count.
    pub cpu_cores_logical: usize,
    /// Total physical RAM in GiB (rounded to two decimals).
    pub total_ram_gb: f64,
    /// Long OS version plus kernel version.
    pub os: String,
    /// Full `rustc --version` line.
    pub rust_version: String,
    /// Full `python --version` line for the configured Python executable.
    pub python_version: String,
}

impl HardwareInfo {
    /// Capture the current machine's hardware and toolchain versions.
    ///
    /// # Errors
    /// Returns an error only when `sysinfo` cannot initialize; version
    /// lookups record an explicit "unavailable" string instead of failing.
    pub fn capture(python_executable: &str) -> Result<Self> {
        let mut system =
            sysinfo::System::new().context("initializing sysinfo for hardware capture")?;
        system.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());
        system.refresh_memory();

        let cpus = system.cpus();
        let cpu_model = cpus
            .first()
            .map(|cpu| cpu.brand().trim().to_string())
            .filter(|brand| !brand.is_empty())
            .unwrap_or_else(|| "unknown".to_string());
        let total_ram_gb = (system.total_memory() as f64 / 1024f64.powi(3) * 100.0).round() / 100.0;
        let os = match (
            sysinfo::System::long_os_version(),
            sysinfo::System::kernel_version(),
        ) {
            (Ok(long), Ok(kernel)) => format!("{long} (kernel {kernel})"),
            (Ok(long), Err(_)) => long,
            (Err(_), Ok(kernel)) => format!("kernel {kernel}"),
            (Err(_), Err(_)) => "unknown".to_string(),
        };

        Ok(Self {
            cpu_model,
            cpu_cores_logical: cpus.len(),
            total_ram_gb,
            os,
            rust_version: command_version("rustc", &["--version"]),
            python_version: command_version(python_executable, &["--version"]),
        })
    }

    /// Serialize to the value stored under `hardware`.
    ///
    /// # Errors
    /// Never in practice for this plain struct.
    pub fn to_value(&self) -> Result<Value> {
        serde_json::to_value(self).context("serializing hardware info")
    }
}

/// First line of `program args...` output, or an explicit "unavailable" note.
fn command_version(program: &str, args: &[&str]) -> String {
    match std::process::Command::new(program).args(args).output() {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let text = if stdout.is_empty() { stderr } else { stdout };
            if text.is_empty() {
                format!("{program}: no version output")
            } else {
                text
            }
        }
        Ok(output) => format!("{program}: exited with {:?}", output),
        Err(error) => format!("{program}: unavailable ({error})"),
    }
}

/// Static methodology notes recorded in every `results.json` (plan section 4).
///
/// These are the honest caveats the numbers must always travel with — most
/// importantly the payload-model choice, the logging normalization and the
/// in-process baseline definition.
#[must_use]
pub fn general_notes() -> Value {
    json!({
        "general": [
            "Baseline (direct-to-mock) calls MockOpenAIUpstream::respond() in-process with no HTTP hop; proxy overhead = proxy path - baseline for the same QPS level and includes connect, serde and all proxy policy work.",
            "Payload: {model, messages:[{role:user, content:'x'.repeat(payload_chars)}]} (~250 prompt tokens at the default 1000 chars).",
            "Payload model defaults to 'mock': both proxies hardcode a 1,000,000 micro-cent per-tenant budget with no env override, and gpt-4o pricing (250,000 prompt + 1,000,000 completion micro-cents per 1k tokens) exhausts it after 3 requests. 'mock' prices at 1 micro-cent per 1k tokens -> 0 micro-cents per request after integer division, so a 30s window at 500 qps never trips the budget. Both proxies share the integer pricing table, so the comparison is unaffected. Re-run with --payload-model gpt-4o only for a smoke test: expect 429s after ~3 requests.",
            "Logging normalized for a fair comparison: the Rust child runs with RUST_LOG=warn and the Python child with uvicorn --log-level warning --no-access-log, so default per-request log I/O (5 tracing lines per request vs one access log line) does not skew either proxy.",
            "Trace store is in-memory: DATABASE_URL and the Upstash variables are removed from the child environments so persistence I/O adds no noise (plan section 2: persistence is out of scope).",
            "Warmup traffic is paced at the same QPS as the measured window and discarded; the measured window then runs for duration_seconds.",
            "RSS is the per-PID resident set (working set on Windows) sampled every rss_sample_interval_ms; idle = one sample taken after warmup and before the load window; loaded = median of the in-window samples.",
            "Headline numbers are the median of runs_per_config independent runs, each with a full proxy process restart; no outlier removal is applied (plan section 1.3).",
            "Latencies are end-to-end microseconds (connect + send + full response body) for successful 2xx requests only; failures are counted separately and never enter the percentiles.",
            "results.json is written only by benchmark_runner after a completed run: a failed run exits non-zero and writes nothing."
        ]
    })
}

/// A fresh `results.json` skeleton: hardware captured now, both proxies
/// marked pending, no measured numbers anywhere.
///
/// # Errors
/// Propagates a `sysinfo` initialization failure.
pub fn results_document(cfg: &BenchmarkConfig, python_executable: &str) -> Result<Value> {
    let hardware = HardwareInfo::capture(python_executable)?;
    Ok(json!({
        "schema_version": SCHEMA_VERSION,
        "timestamp_utc": utc_timestamp(),
        "hardware": hardware.to_value()?,
        "proxies": {
            "rust": json!({"name": "trace-vault-proxy", "status": "pending"}),
            "python": json!({"name": "trace-vault-py", "status": "pending"}),
        },
        "benchmark_config": serde_json::to_value(cfg).context("serializing benchmark config")?,
        "results": {
            "rust": json!({"status": "pending"}),
            "python": json!({"status": "pending"}),
        },
        "notes": general_notes(),
    }))
}

/// Load an existing results file or create a fresh skeleton.
///
/// # Errors
/// Returns an error when the file exists but is unreadable, is not JSON, or
/// carries an unknown `schema_version` — never silently overwrites data.
pub fn load_or_init_document(
    path: &Path,
    cfg: &BenchmarkConfig,
    python_executable: &str,
) -> Result<Value> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let document: Value =
                serde_json::from_str(&text).context("parsing the existing results file")?;
            match document.get("schema_version").and_then(Value::as_str) {
                Some(SCHEMA_VERSION) => Ok(document),
                Some(other) => bail!(
                    "existing results file {} uses schema_version {other}; this harness writes {SCHEMA_VERSION}. Move the file aside before re-running.",
                    path.display()
                ),
                None => bail!(
                    "existing results file {} has no schema_version; refusing to merge into an unknown document",
                    path.display()
                ),
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            results_document(cfg, python_executable)
        }
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

/// Everything one completed proxy run contributes to the document.
pub struct MergeRequest<'a> {
    /// Configuration of this run (must match the document's).
    pub cfg: &'a BenchmarkConfig,
    /// Which proxy was measured.
    pub proxy: ProxyKind,
    /// Driver provenance recorded under `proxies.<key>`.
    pub proxy_meta: Value,
    /// The measured result recorded under `results.<key>`.
    pub result: &'a ProxyRunResult,
    /// Driver caveats recorded under `notes.<key>`.
    pub caveats: Vec<String>,
    /// Python executable used for the hardware capture refresh.
    pub python_executable: &'a str,
}

/// Merge one proxy's completed result into the document in place.
///
/// The other proxy's section is preserved, so the Rust and Python runs can
/// target the same file in either order. A `benchmark_config` mismatch is a
/// hard error: mixing configurations in one artifact would fabricate a
/// comparison that never happened.
///
/// # Errors
/// Returns an error on a schema mismatch, a `benchmark_config` mismatch, or a
/// malformed document — in every case the caller writes nothing.
pub fn merge_results(document: &mut Value, request: &MergeRequest<'_>) -> Result<()> {
    let key = request.proxy.as_str();
    if document.get("schema_version").and_then(Value::as_str) != Some(SCHEMA_VERSION) {
        bail!("refusing to merge into a document without schema_version {SCHEMA_VERSION}");
    }
    let current = serde_json::to_value(request.cfg).context("serializing benchmark config")?;
    let existing = document
        .get("benchmark_config")
        .cloned()
        .unwrap_or(Value::Null);
    if existing != current {
        bail!(
            "refusing to merge: the existing results file was produced with a different benchmark_config ({existing}) than this run ({current}); use a fresh --out path"
        );
    }

    let hardware = HardwareInfo::capture(request.python_executable)?;
    document["timestamp_utc"] = json!(utc_timestamp());
    document["hardware"] = hardware.to_value()?;

    let mut meta = request.proxy_meta.clone();
    if let Value::Object(map) = &mut meta {
        map.insert("status".to_string(), json!("measured"));
    }
    let mut proxies = document
        .get_mut("proxies")
        .and_then(|arg0: &mut Value| Value::as_object(&*arg0))
        .cloned()
        .unwrap_or_default();
    proxies.insert(key.to_string(), meta);
    document["proxies"] = Value::Object(proxies);

    let mut result_value = request.result.to_value()?;
    if let Value::Object(map) = &mut result_value {
        map.insert("status".to_string(), json!("measured"));
    }
    if let Some(results) = document
        .get_mut("results")
        .filter(|value| value.is_object())
    {
        if let Value::Object(map) = results {
            map.insert(key.to_string(), result_value.clone());
        }
    } else {
        let mut results = Map::new();
        results.insert(key.to_string(), result_value);
        document["results"] = Value::Object(results);
    }

    let mut notes = document
        .get_mut("notes")
        .and_then(|arg0: &mut Value| Value::as_object(&*arg0))
        .cloned()
        .unwrap_or_default();
    notes.insert(key.to_string(), json!(request.caveats));
    document["notes"] = Value::Object(notes);

    Ok(())
}

/// Write pretty JSON atomically (temp file + rename), so a crash mid-write
/// can never leave a truncated artifact behind.
///
/// # Errors
/// Propagates filesystem errors from the temp write or the rename.
pub fn write_json_atomic(path: &Path, document: &Value) -> Result<()> {
    let text =
        serde_json::to_string_pretty(document).context("serializing the results document")?;
    let temp = path.with_extension(format!("json.tmp-{}", std::process::id()));
    std::fs::write(&temp, text)
        .with_context(|| format!("writing the temporary results file {}", temp.display()))?;
    std::fs::rename(&temp, path)
        .with_context(|| format!("renaming {} into place", temp.display()))?;
    Ok(())
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
pub fn utc_timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    format_epoch_utc(secs)
}

/// Format Unix seconds as a UTC timestamp (civil-from-days, no dependency).
#[must_use]
pub fn format_epoch_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let time_of_day = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time_of_day / 3600,
        (time_of_day % 3600) / 60,
        time_of_day % 60
    )
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to (y, m, d).
fn civil_from_days(days_since_epoch: i64) -> (i64, u64, u64) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365; // [0, 399]
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_index = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = day_of_year - (153 * month_index + 2) / 5 + 1; // [1, 31]
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    }; // [1, 12]
    (if month <= 2 { year + 1 } else { year }, month, day)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "trace-vault-bench-{}-{}.json",
            name,
            std::process::id()
        ))
    }

    fn sample_latency_stats() -> LatencyStats {
        LatencyStats::from_samples(&[1, 2, 3, 4, 5], 0).expect("five samples produce stats")
    }

    fn qps_result(qps: u64, base_us: u64) -> QpsResult {
        let runs = (1..=5)
            .map(|run| RunOutcome {
                run,
                latency: LatencyStats::from_samples(&[base_us + run as u64], 0)
                    .expect("one sample produces stats"),
                rss_idle_mb: 10.0,
                rss_loaded_mb: 20.0,
                rss_samples: 60,
            })
            .collect::<Vec<RunOutcome>>();
        let median = RunMedian::from_runs(&runs).expect("five runs produce a median");
        QpsResult {
            qps,
            runs,
            median: median.clone(),
            overhead_us: Percentiles {
                p50_us: median.p50_us - 5.0,
                p95_us: median.p95_us - 5.0,
                p99_us: median.p99_us - 5.0,
            },
        }
    }

    fn proxy_result(kind: ProxyKind) -> ProxyRunResult {
        ProxyRunResult {
            proxy: kind,
            status: "measured".to_string(),
            baseline_direct_mock_us: sample_latency_stats(),
            by_qps: std::collections::BTreeMap::from([(10_u64, qps_result(10, 100))]),
        }
    }

    fn merge_request<'a>(
        cfg: &'a BenchmarkConfig,
        kind: ProxyKind,
        result: &'a ProxyRunResult,
    ) -> MergeRequest<'a> {
        MergeRequest {
            cfg,
            proxy: kind,
            proxy_meta: json!({"name": "test-proxy", "commit": "deadbeef"}),
            result,
            caveats: vec!["test caveat".to_string()],
            python_executable: "python",
        }
    }

    #[test]
    fn document_round_trip_records_only_measured_results() {
        // The artifact path: a fresh document starts pending, merge_results only
        // accepts completed runs, the written file re-reads with the measured
        // numbers, and both proxies can accumulate into one document.
        let path = temp_path("document-round-trip");
        let _ = std::fs::remove_file(&path);
        let cfg = BenchmarkConfig::default();

        let rust = proxy_result(ProxyKind::Rust);
        let mut document = load_or_init_document(&path, &cfg, "python").expect("fresh document");
        merge_results(&mut document, &merge_request(&cfg, ProxyKind::Rust, &rust))
            .expect("rust merge");
        write_json_atomic(&path, &document).expect("atomic write");

        let reread = load_or_init_document(&path, &cfg, "python").expect("re-read");
        let rust_results = reread
            .pointer("/results/rust")
            .expect("rust results present");
        assert_eq!(rust_results.pointer("/status"), Some(&json!("measured")));
        // qps_result(10, 100): run latencies 101..105, median 103.
        assert_eq!(
            rust_results.pointer("/by_qps/10/median/p50_us"),
            Some(&json!(103.0))
        );
        assert_eq!(
            rust_results.pointer("/by_qps/10/overhead_us/p50_us"),
            Some(&json!(98.0))
        );
        assert!(
            reread
                .pointer("/hardware/cpu_model")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|cpu| !cpu.is_empty()),
            "hardware captured"
        );

        // A second proxy merges into the same document without losing the first.
        let python = proxy_result(ProxyKind::Python);
        let mut second = load_or_init_document(&path, &cfg, "python").expect("reload");
        merge_results(
            &mut second,
            &merge_request(&cfg, ProxyKind::Python, &python),
        )
        .expect("python merge");
        write_json_atomic(&path, &second).expect("rewrite");

        let final_document = load_or_init_document(&path, &cfg, "python").expect("final re-read");
        assert!(final_document.pointer("/results/rust/by_qps/10").is_some());
        assert!(final_document
            .pointer("/results/python/by_qps/10")
            .is_some());

        // A mismatched config must refuse to merge (no silent fabrication).
        let other_cfg = BenchmarkConfig {
            qps_levels: vec![10],
            ..Default::default()
        };
        assert!(
            merge_results(
                &mut second,
                &merge_request(&other_cfg, ProxyKind::Python, &python)
            )
            .is_err(),
            "config mismatch must be rejected"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn proxy_kind_round_trips_through_cli_tokens() {
        assert_eq!(ProxyKind::parse("rust"), Some(ProxyKind::Rust));
        assert_eq!(ProxyKind::parse("RUST"), Some(ProxyKind::Rust));
        assert_eq!(ProxyKind::parse("py"), Some(ProxyKind::Python));
        assert_eq!(ProxyKind::parse("python"), Some(ProxyKind::Python));
        assert_eq!(ProxyKind::parse("go"), None);
        assert_eq!(ProxyKind::Rust.as_str(), "rust");
        assert_eq!(ProxyKind::Python.to_string(), "python");
    }

    #[test]
    fn default_config_matches_the_plan_ladder() {
        let cfg = BenchmarkConfig::default();
        assert_eq!(cfg.qps_levels, vec![10, 50, 100, 200, 500]);
        assert_eq!(cfg.duration_seconds, 30);
        assert_eq!(cfg.warmup_seconds, 10);
        assert_eq!(cfg.runs_per_config, 5);
        assert_eq!(cfg.payload_chars, 1000);
        assert_eq!(cfg.rss_sample_interval_ms, 500);
        assert_eq!(cfg.payload_model, "mock");
        cfg.validate().expect("the plan default config is valid");
    }

    #[test]
    fn config_validation_rejects_impossible_inputs() {
        let cases: Vec<(&str, BenchmarkConfig)> = vec![
            (
                "empty ladder",
                BenchmarkConfig {
                    qps_levels: vec![],
                    ..Default::default()
                },
            ),
            (
                "zero qps",
                BenchmarkConfig {
                    qps_levels: vec![10, 0],
                    ..Default::default()
                },
            ),
            (
                "qps above the safety cap",
                BenchmarkConfig {
                    qps_levels: vec![MAX_QPS_LEVEL + 1],
                    ..Default::default()
                },
            ),
            (
                "zero runs",
                BenchmarkConfig {
                    runs_per_config: 0,
                    ..Default::default()
                },
            ),
            (
                "zero duration",
                BenchmarkConfig {
                    duration_seconds: 0,
                    ..Default::default()
                },
            ),
            (
                "zero warmup",
                BenchmarkConfig {
                    warmup_seconds: 0,
                    ..Default::default()
                },
            ),
            (
                "empty payload",
                BenchmarkConfig {
                    payload_chars: 0,
                    ..Default::default()
                },
            ),
            (
                "zero rss interval",
                BenchmarkConfig {
                    rss_sample_interval_ms: 0,
                    ..Default::default()
                },
            ),
        ];
        for (what, cfg) in cases {
            assert!(cfg.validate().is_err(), "{what} must be rejected");
        }
    }

    #[test]
    fn sanitized_config_sorts_and_dedups_qps_levels() {
        let cfg = BenchmarkConfig {
            qps_levels: vec![200, 10, 50, 10],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(cfg.qps_levels, vec![10, 50, 200]);
    }

    #[test]
    fn pacing_interval_matches_qps() {
        assert_eq!(BenchmarkConfig::pacing_interval(1), Duration::from_secs(1));
        assert_eq!(
            BenchmarkConfig::pacing_interval(10),
            Duration::from_millis(100)
        );
        assert_eq!(
            BenchmarkConfig::pacing_interval(500),
            Duration::from_millis(2)
        );
    }

    #[test]
    fn payload_carries_the_configured_model_and_size() {
        let cfg = BenchmarkConfig {
            payload_model: "gpt-4o".to_string(),
            payload_chars: 1000,
            ..Default::default()
        };
        let payload = cfg.payload();
        assert_eq!(payload["model"], "gpt-4o");
        assert_eq!(
            payload["messages"][0]["content"]
                .as_str()
                .expect("string")
                .len(),
            1000
        );
    }

    #[test]
    fn latency_stats_known_input() {
        let stats = LatencyStats::from_samples(&[1, 2, 3, 4, 5], 3).expect("five samples");
        assert_eq!(stats.samples, 5);
        assert_eq!(stats.failed_requests, 3);
        assert!((stats.min_us - 1.0).abs() < 1e-9);
        assert!((stats.max_us - 5.0).abs() < 1e-9);
        assert!((stats.mean_us - 3.0).abs() < 1e-9);
        assert!((stats.stddev_us - 2.0_f64.sqrt()).abs() < 1e-9);
        assert!((stats.percentiles.p50_us - 3.0).abs() < 1e-9);
        assert!((stats.percentiles.p95_us - 4.8).abs() < 1e-9);
        assert!((stats.percentiles.p99_us - 4.96).abs() < 1e-9);
        assert!(
            LatencyStats::from_samples(&[], 0).is_none(),
            "no samples means no stats"
        );
    }

    #[test]
    fn percentiles_subtract_component_wise() {
        let proxy = Percentiles {
            p50_us: 100.0,
            p95_us: 200.0,
            p99_us: 300.0,
        };
        let baseline = Percentiles {
            p50_us: 80.0,
            p95_us: 150.0,
            p99_us: 250.0,
        };
        let overhead = proxy.subtract(&baseline);
        assert_eq!(
            overhead,
            Percentiles {
                p50_us: 20.0,
                p95_us: 50.0,
                p99_us: 50.0
            }
        );
    }

    #[test]
    fn rss_sample_converts_to_megabytes() {
        let sample = RssSample {
            elapsed_ms: 10,
            rss_bytes: (5.0 * MEGABYTE) as u64,
        };
        assert!((sample.rss_mb() - 5.0).abs() < 1e-6, "1024^2 bytes per MB");
    }

    #[test]
    fn run_median_takes_the_middle_run() {
        let runs: Vec<RunOutcome> = (1..=5)
            .map(|run| RunOutcome {
                run,
                latency: LatencyStats::from_samples(&[(run as u64) * 10], 0)
                    .expect("one sample produces stats"),
                rss_idle_mb: run as f64,
                rss_loaded_mb: (run as f64) * 2.0,
                rss_samples: run,
            })
            .collect();
        let median = RunMedian::from_runs(&runs).expect("five runs produce a median");
        assert!((median.p50_us - 30.0).abs() < 1e-9, "run 3 is the median");
        assert!((median.rss_idle_mb - 3.0).abs() < 1e-9);
        assert!((median.rss_loaded_mb - 6.0).abs() < 1e-9);
        assert_eq!(median.samples, 1); // median of five single-sample runs: each run has 1 latency sample
        assert!(
            RunMedian::from_runs(&[]).is_none(),
            "no runs means no median"
        );
    }

    #[test]
    fn fresh_document_marks_both_proxies_pending() {
        let cfg = BenchmarkConfig::default();
        let doc = results_document(&cfg, "python").expect("fresh document");
        assert_eq!(doc["schema_version"], SCHEMA_VERSION);
        assert_eq!(doc["proxies"]["rust"]["status"], "pending");
        assert_eq!(doc["proxies"]["python"]["status"], "pending");
        assert_eq!(doc["results"]["rust"]["status"], "pending");
        assert!(
            doc["results"]["rust"].get("by_qps").is_none(),
            "no measured numbers in a skeleton"
        );
        assert!(doc["results"]["python"].get("by_qps").is_none());
        assert!(doc["timestamp_utc"]
            .as_str()
            .expect("timestamp")
            .ends_with('Z'));
        assert!(
            doc["hardware"]["cpu_cores_logical"]
                .as_u64()
                .expect("cores")
                >= 1,
            "hardware capture must find at least one logical core"
        );
    }
}
