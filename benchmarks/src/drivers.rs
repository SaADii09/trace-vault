//! Proxy driver abstractions for the Step 4 benchmark harness.
//!
//! Plan section 3: the harness needs to spawn and control both a Rust
//! (axum) proxy and a Python (FastAPI) proxy, acquire ephemeral ports
//! via `portpicker`, poll each proxy's `/health` readiness endpoint, and
//! terminate them when the run finishes.
//!
//! Windows note: there is no portable SIGTERM on Windows, so "graceful" stop
//! is `Child::kill()` followed by a bounded `wait`. On Unix the same call
//! delivers SIGKILL; a SIGTERM-then-SIGKILL ladder can be added if needed.

use portpicker::pick_unused_port;
use std::net::SocketAddr;
use std::process::Command;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::StatusCode;

use crate::ProxyKind;

/// Error kind for driver operations.
#[derive(Debug, Clone)]
pub enum ProxyDriverError {
    PortAcquisition,
    ProcessStart(String),
    HealthTimeout(Duration),
    NotHealthy,
    GracefulStop,
}

impl std::fmt::Display for ProxyDriverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProxyDriverError::PortAcquisition => write!(f, "port acquisition failed"),
            ProxyDriverError::ProcessStart(s) => write!(f, "process failed to start: {s}"),
            ProxyDriverError::HealthTimeout(d) => write!(f, "health check timeout after {d:?}"),
            ProxyDriverError::NotHealthy => write!(f, "proxy not healthy after spawn"),
            ProxyDriverError::GracefulStop => {
                write!(f, "graceful stop failed: process still running")
            }
        }
    }
}

impl std::error::Error for ProxyDriverError {}

/// A trait abstracting the spawning, health-checking, and shutdown of a proxy
/// process (Rust axum or Python FastAPI).
pub trait ProxyDriver: Send + Sync {
    /// The kind of proxy this driver operates on.
    fn kind(&self) -> ProxyKind;

    /// Spawn the proxy process and return its PID and the address it bound to.
    ///
    /// # Errors
    /// Returns an error if the process fails to start or the port cannot be
    /// acquired.
    fn spawn(&mut self) -> Result<(u32, SocketAddr), ProxyDriverError>;

    /// Poll the proxy's `/health` endpoint until it answers healthy or the
    /// timeout expires.
    ///
    /// # Errors
    /// `HealthTimeout` when the deadline passes without a healthy response.
    fn wait_healthy(&self, timeout: Duration) -> Result<(), ProxyDriverError>;

    /// Terminate the proxy process (see the Windows note in the module docs).
    ///
    /// # Errors
    /// `GracefulStop` when no process is tracked or it cannot be stopped.
    fn graceful_stop(&mut self, grace_period: Duration) -> Result<(), ProxyDriverError>;
}

/// Shared `/health` polling for both drivers.
fn poll_health(addr: SocketAddr, timeout: Duration) -> Result<(), ProxyDriverError> {
    let url = format!("http://{addr}/health");
    let client = Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| ProxyDriverError::ProcessStart(format!("health client: {e}")))?;
    let started = Instant::now();
    while started.elapsed() < timeout {
        if let Ok(response) = client.get(&url).send() {
            if response.status() == StatusCode::OK {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(ProxyDriverError::HealthTimeout(started.elapsed()))
}

/// Resolve the Rust proxy binary path, adding the Windows `.exe` suffix when
/// the extensionless path does not exist.
fn rust_proxy_binary() -> String {
    if let Ok(path) = std::env::var("TRACE_VAULT_PROXY_BIN") {
        return path;
    }
    let plain = "services/proxy-rs/target/release/trace-vault-proxy".to_string();
    if std::path::Path::new(&plain).exists() {
        return plain;
    }
    #[cfg(windows)]
    let with_ext = format!("{plain}.exe");
    #[cfg(not(windows))]
    let with_ext = plain.clone();
    with_ext
}

/// Rust implementation of [`ProxyDriver`] that spawns the `trace-vault-proxy`
/// binary from `services/proxy-rs`.
pub struct RustDriver {
    kind: ProxyKind,
    process: Option<std::process::Child>,
    addr: Option<SocketAddr>,
}

impl RustDriver {
    /// Create a new Rust driver.
    #[must_use]
    pub fn new() -> Self {
        Self {
            kind: ProxyKind::Rust,
            process: None,
            addr: None,
        }
    }
}

impl ProxyDriver for RustDriver {
    fn kind(&self) -> ProxyKind {
        self.kind
    }

    fn spawn(&mut self) -> Result<(u32, SocketAddr), ProxyDriverError> {
        let port = pick_unused_port().ok_or(ProxyDriverError::PortAcquisition)?;
        let addr = SocketAddr::from(([127, 0, 0, 1], port));

        let mut cmd = Command::new(rust_proxy_binary());
        cmd.arg("--port").arg(port.to_string());
        // The proxy reads PROXY_PORT as a clap env fallback; set it too so the
        // binary is correct even if the flag name ever changes.
        cmd.env("PROXY_PORT", port.to_string());
        cmd.env("CHRONOS_MOCK_UPSTREAM", "true");
        cmd.env("RUST_LOG", "warn");

        let child = cmd
            .spawn()
            .map_err(|e| ProxyDriverError::ProcessStart(e.to_string()))?;
        let pid = child.id();
        self.process = Some(child);
        self.addr = Some(addr);
        Ok((pid, addr))
    }

    fn wait_healthy(&self, timeout: Duration) -> Result<(), ProxyDriverError> {
        let addr = self.addr.ok_or(ProxyDriverError::NotHealthy)?;
        poll_health(addr, timeout)
    }

    fn graceful_stop(&mut self, grace_period: Duration) -> Result<(), ProxyDriverError> {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();
            let deadline = Instant::now() + grace_period;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => return Ok(()),
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Ok(None) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Ok(());
                    }
                    Err(_) => {
                        let _ = child.wait();
                        return Ok(());
                    }
                }
            }
        }
        Err(ProxyDriverError::GracefulStop)
    }
}

/// Python implementation of [`ProxyDriver`] that spawns a `uvicorn` server
/// from `services/proxy-py`.
pub struct PythonDriver {
    kind: ProxyKind,
    process: Option<std::process::Child>,
    addr: Option<SocketAddr>,
}

impl PythonDriver {
    /// Create a new Python driver.
    #[must_use]
    pub fn new() -> Self {
        Self {
            kind: ProxyKind::Python,
            process: None,
            addr: None,
        }
    }
}

impl ProxyDriver for PythonDriver {
    fn kind(&self) -> ProxyKind {
        self.kind
    }

    fn spawn(&mut self) -> Result<(u32, SocketAddr), ProxyDriverError> {
        let port = pick_unused_port().ok_or(ProxyDriverError::PortAcquisition)?;
        let addr = SocketAddr::from(([127, 0, 0, 1], port));

        // `python` resolves on Windows and most Linux images; `python3` is the
        // fallback. Both are overridable via PYTHON_EXECUTABLE.
        let python_executable = std::env::var("PYTHON_EXECUTABLE").unwrap_or_else(|_| {
            if Command::new("python").arg("--version").output().is_ok() {
                "python".to_string()
            } else {
                "python3".to_string()
            }
        });

        let app_path =
            std::env::var("TRACE_VAULT_PY_APP").unwrap_or_else(|_| "app.main:app".to_string());

        let mut cmd = Command::new(python_executable);
        cmd.current_dir("services/proxy-py");
        cmd.arg("-m").arg("uvicorn").arg(&app_path);
        cmd.arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string());
        cmd.arg("--log-level").arg("warning").arg("--no-access-log");

        let child = cmd
            .spawn()
            .map_err(|e| ProxyDriverError::ProcessStart(e.to_string()))?;
        let pid = child.id();
        self.process = Some(child);
        self.addr = Some(addr);
        Ok((pid, addr))
    }

    fn wait_healthy(&self, timeout: Duration) -> Result<(), ProxyDriverError> {
        let addr = self.addr.ok_or(ProxyDriverError::NotHealthy)?;
        poll_health(addr, timeout)
    }

    fn graceful_stop(&mut self, grace_period: Duration) -> Result<(), ProxyDriverError> {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();
            let deadline = Instant::now() + grace_period;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => return Ok(()),
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Ok(None) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Ok(());
                    }
                    Err(_) => {
                        let _ = child.wait();
                        return Ok(());
                    }
                }
            }
        }
        Err(ProxyDriverError::GracefulStop)
    }
}

impl Default for RustDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for PythonDriver {
    fn default() -> Self {
        Self::new()
    }
}
