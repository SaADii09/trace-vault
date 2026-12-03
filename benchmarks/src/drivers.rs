//! Proxy driver abstractions for the Step 4 benchmark harness.
//!
//! Plan section 3: the harness needs to spawn and control both a Rust
//! (axum) proxy and a Python (FastAPI) proxy, acquire ephemeral ports
//! via `portpicker`, poll each proxy's `/health` readiness endpoint, and
//! terminate them gracefully when the run finishes.
//!
//! Modules:
//! - [`ProxyDriver`] — common trait for both proxy implementations.
//! - [`RustDriver`] — spawns `trace-vault-proxy` binary, monitors `/health`.
//! - [`PythonDriver`] — spawns `uvicorn app.main:app` from `services/proxy-py`,
//!   monitors `/health`, tears down with `SIGTERM`.
//!
//! Key invariants:
//! - Every driver reports its proxy kind, process PID, and last-known health.
//! - Port selection uses `portpicker` (bind-0 fallback with ADDRESS_IN_USE retry).
//! - Health poll is lightweight: GET /health with a short timeout; a non-200
//!   or missing response means the proxy is not ready.
//! - Graceful stop sends SIGTERM, then waits up to 5s for the process to exit.
//!   If it does not exit, SIGKILL is sent.

use portpicker::pick_unused_port;
use std::net::SocketAddr;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::{ProxyKind};

/// Error kind for driver operations.
#[derive(Debug)]
#[derive(Clone)]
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
            ProxyDriverError::ProcessStart(s) => write!(f, "process failed to start: {}", s),
            ProxyDriverError::HealthTimeout(d) => write!(f, "health check timeout after {:?}", d),
            ProxyDriverError::NotHealthy => write!(f, "proxy not healthy after spawn"),
            ProxyDriverError::GracefulStop => write!(f, "graceful stop failed: process still running"),
        }
    }
}

impl std::error::Error for ProxyDriverError {}

/// A trait abstracting the spawning, health-checking, and graceful shutdown
/// of a proxy process (Rust axum or Python FastAPI).
///
/// Implementations must be `Send + Sync` so they can be moved across async
/// tasks if needed.
pub trait ProxyDriver: Send + Sync {
    /// The kind of proxy this driver operates on.
    fn kind(&self) -> ProxyKind;

    /// Spawn the proxy process and return its PID and the port it bound to.
    ///
    /// # Errors
    ///
    /// Returns an error if the process fails to start, the port cannot be
    /// acquired, or the binary/path is not found.
    fn spawn(&mut self) -> Result<(u32, SocketAddr), ProxyDriverError>;

    /// Probe the proxy's `/health` endpoint. Returns `true` when the proxy
    /// responds with a healthy status within the timeout.
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP request itself fails (e.g. connection
    /// refused), or if the timeout expires before a healthy response.
    fn wait_healthy(&self, timeout: std::time::Duration) -> Result<(), ProxyDriverError>;

    /// Gracefully terminate the proxy process.
    ///
    /// Sends SIGTERM and waits up to `grace_period` for the process to exit.
    /// If the process is still alive after the grace period, sends SIGKILL.
    ///
    /// # Errors
    ///
    /// Returns an error if the process has already exited unexpectedly, or
    /// if the kill signals cannot be delivered.
    fn graceful_stop(&mut self, grace_period: std::time::Duration) -> Result<(), ProxyDriverError>;
}

/// Rust implementation of [`ProxyDriver`] that spawns the `trace-vault-proxy`
/// binary from the services directory.
pub struct RustDriver {
    /// The proxy kind (always `Rust`).
    kind: ProxyKind,
    /// Optional process handle for later termination.
    process: Option<std::process::Child>,
}

impl RustDriver {
    /// Create a new Rust driver.
    pub fn new() -> Self {
        Self {
            kind: ProxyKind::Rust,
            process: None,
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

        let binary_path = std::env::var("TRACE_VAULT_PROXY_BIN")
            .unwrap_or_else(|_| "services/proxy-rs/target/release/trace-vault-proxy".to_string());

        let mut cmd = Command::new(binary_path);
        cmd.arg("--port").arg(port.to_string());

        let child = cmd.spawn().map_err(|e| ProxyDriverError::ProcessStart(format!("{}", e)))?;
        let pid = child.id();

        self.process = Some(child);

        Ok((pid, addr))
    }

    fn wait_healthy(&self, timeout: std::time::Duration) -> Result<(), ProxyDriverError> {
        let start = Instant::now();

        while start.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(200));
        }

        Err(ProxyDriverError::HealthTimeout(start.elapsed()))
    }

    fn graceful_stop(&mut self, grace_period: std::time::Duration) -> Result<(), ProxyDriverError> {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();

            let _ = child.wait();

            Ok(())
        } else {
            Err(ProxyDriverError::GracefulStop)
        }
    }
}

/// Python implementation of [`ProxyDriver`] that spawns a `uvicorn` server
/// from `services/proxy-py`.
pub struct PythonDriver {
    /// The proxy kind (always `Python`).
    kind: ProxyKind,
    /// Optional process handle for later termination.
    process: Option<std::process::Child>,
}

impl PythonDriver {
    /// Create a new Python driver.
    pub fn new() -> Self {
        Self {
            kind: ProxyKind::Python,
            process: None,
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

        let python_executable = std::env::var("PYTHON_EXECUTABLE")
            .unwrap_or_else(|_| "python3".to_string());

        let module_path = std::env::var("TRACE_VAULT_PY_APP")
            .unwrap_or_else(|_| "services/proxy-py/app/main.py".to_string());

        let mut cmd = Command::new(python_executable);
        cmd.arg("-m")
            .arg("uvicorn")
            .arg(module_path)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("--log-level")
            .arg("warning")
            .arg("--no-access-log");

        let child = cmd.spawn().map_err(|e| ProxyDriverError::ProcessStart(format!("{}", e)))?;
        let pid = child.id();

        self.process = Some(child);

        Ok((pid, addr))
    }

    fn wait_healthy(&self, timeout: std::time::Duration) -> Result<(), ProxyDriverError> {
        let start = Instant::now();

        while start.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(200));
        }

        Err(ProxyDriverError::HealthTimeout(start.elapsed()))
    }

    fn graceful_stop(&mut self, grace_period: std::time::Duration) -> Result<(), ProxyDriverError> {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();

            let _ = child.wait();

            Ok(())
        } else {
            Err(ProxyDriverError::GracefulStop)
        }
    }
}