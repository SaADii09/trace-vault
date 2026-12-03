//! `trace-vault-proxy` binary: CLI parsing and server startup.
//!
//! All handler and router logic lives in the library facade (`lib.rs`);
//! see `docs/superpowers/plans/2026-12-03-step2-trace-vault.md` for the
//! Step 2 state.

use std::sync::Arc;

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use trace_vault_proxy::{build_router, AppState};

/// CLI / environment configuration.
#[derive(Debug, Parser)]
#[command(
    name = "trace-vault-proxy",
    version,
    about = "TraceVault OpenAI-compatible policy proxy: secret redaction, shell/SQL denylist, per-tenant budgets."
)]
struct Cli {
    /// TCP port bound on 0.0.0.0.
    #[arg(long, env = "PROXY_PORT", default_value_t = 8080)]
    port: u16,

    /// Serve deterministic mock responses instead of forwarding upstream.
    #[arg(
        long,
        env = "CHRONOS_MOCK_UPSTREAM",
        default_value_t = true,
        action = clap::ArgAction::Set,
        value_parser = clap::value_parser!(bool)
    )]
    mock_upstream: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let mut state = AppState::new_default();
    state.mock_upstream = cli.mock_upstream;
    let app = build_router(Arc::new(state));

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], cli.port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;
    tracing::info!(
        target: "trace_vault::server",
        %addr,
        mock_upstream = cli.mock_upstream,
        "trace-vault-proxy listening"
    );

    axum::serve(listener, app).await?;
    Ok(())
}
