//! `trace-vault-proxy` — TraceVault OpenAI-compatible policy proxy.
//!
//! Step 2 state (see `docs/superpowers/plans/2026-12-03-step2-trace-vault.md`):
//! - axum router with handlers for `/health`, `/v1/chat/completions`,
//!   `/v1/mcp/intercept`, `/v1/traces`, and `/v1/policies`.
//! - Policy engine active: secret redaction, shell/SQL denylists, MCP
//!   tool-call rules, and per-tenant budgets.
//! - Deterministic mock upstream gated by `CHRONOS_MOCK_UPSTREAM`
//!   (default `true`) so local runs never hit the network.
//! - Honest `unimplemented!()` stubs remain only where logic lands in
//!   Step 3 (live upstream forwarding, SQLite trace store).

mod budget;
mod mcp;
mod mock_upstream;
mod policy;
mod redact;
mod traces;

use std::sync::Arc;

use anyhow::Context;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use clap::Parser;
use serde_json::{json, Value};
use tracing_subscriber::EnvFilter;

use crate::budget::{BudgetTracker, DEFAULT_TENANT, DEFAULT_TOKEN_BUDGET_MICROCENTS};
use crate::mcp::intercept as mcp_intercept_tool_call;
use crate::mcp::{JsonRpcRequest, JsonRpcResponse};
use crate::mock_upstream::MockOpenAIUpstream;
use crate::policy::PolicyEngine;
use crate::traces::{InMemoryTraceStore, TraceQuery, TraceRecord, TraceStore};

/// CLI / environment configuration.
#[derive(Debug, Parser)]
#[command(
    name = "trace-vault-proxy",
    version,
    about = "TraceVault OpenAI-compatible policy proxy (Step 1 scaffold)"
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

/// Shared handler state.
struct AppState {
    /// True while `CHRONOS_MOCK_UPSTREAM` mock mode is active.
    mock_upstream: bool,
    /// Policy engine (secret scanner + denylist catalogs + budget wiring).
    policy: PolicyEngine,
    /// Trace store (in-memory until Step 3 swaps in SQLite/Neon).
    traces: Arc<dyn TraceStore>,
    /// Deterministic mock OpenAI upstream.
    mock: MockOpenAIUpstream,
}

/// `GET /health` — liveness plus the current mode.
async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    tracing::info!(target: "trace_vault::health", "GET /health");
    Json(json!({
        "status": "ok",
        "service": "trace-vault-proxy",
        "mock_upstream": state.mock_upstream,
        "step": "2-policy-engine",
    }))
}

/// `POST /v1/chat/completions` — mock-mode completion with redaction scan,
/// budget enforcement, and trace recording. Live upstream forwarding lands
/// in Step 3.
async fn chat_completions(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    tracing::info!(target: "trace_vault::chat", "POST /v1/chat/completions");

    let tenant = headers
        .get("x-tracevault-tenant")
        .and_then(|value| value.to_str().ok())
        .unwrap_or(DEFAULT_TENANT)
        .to_string();

    let prompt_chars: usize = body
        .get("messages")
        .and_then(Value::as_array)
        .map(|messages| messages.iter().map(count_message_chars).sum())
        .unwrap_or(0);

    // Secret redaction scan (placeholder patterns until Step 2 tuning).
    let payload_text = body.to_string();
    let report = state.policy.redact(&payload_text);
    tracing::info!(
        target: "trace_vault::redact",
        matches = report.matches.len(),
        "secret scan complete"
    );

    if !state.mock_upstream {
        // Honest stub: live forwarding (reqwest) lands in Step 3.
        return Err((
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({
                "error": {
                    "type": "not_implemented",
                    "message": "live upstream forwarding lands in Step 3; run with CHRONOS_MOCK_UPSTREAM=true",
                }
            })),
        ));
    }

    // Enforce the per-tenant budget (Step 1 placeholder call shape until
    // Step 5 of the plan wires real model pricing into the handler).
    let estimated_tokens = (prompt_chars as u64 / 4).max(1);
    if let Err(exceeded) = state
        .policy
        .budget()
        .check_and_consume_estimated_tokens(&tenant, estimated_tokens)
    {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": {
                    "type": "budget_exceeded",
                    "tenant": exceeded.tenant,
                    "limit_microcents": exceeded.limit_microcents,
                    "consumed_microcents": exceeded.consumed_microcents,
                    "requested_microcents": exceeded.requested_microcents,
                    "message": "per-tenant budget exhausted",
                }
            })),
        ));
    }

    state.traces.record(TraceRecord {
        id: uuid::Uuid::new_v4(),
        created_at: chrono::Utc::now(),
        tenant: tenant.clone(),
        kind: "chat.completions".to_string(),
        summary: "mock chat completion (Step 1 scaffold)".to_string(),
    });

    let mut response = state.mock.respond(&body);
    response["tracevault"] = json!({
        "tenant": tenant,
        "secret_matches_redacted": report.matches.len(),
        "estimated_tokens": estimated_tokens,
    });

    Ok(Json(response))
}

/// `POST /v1/mcp/intercept` — parses a JSON-RPC 2.0 envelope and applies
/// tool-call policy via `mcp::intercept`. The tenant comes from the
/// `x-tracevault-tenant` header (default tenant when absent).
async fn mcp_intercept(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<JsonRpcRequest>,
) -> Result<Json<JsonRpcResponse>, (StatusCode, Json<Value>)> {
    tracing::info!(
        target: "trace_vault::mcp",
        method = %request.method,
        "POST /v1/mcp/intercept"
    );

    let tenant = headers
        .get("x-tracevault-tenant")
        .and_then(|value| value.to_str().ok())
        .unwrap_or(DEFAULT_TENANT)
        .to_string();

    match mcp_intercept_tool_call(&request, &state.policy, &tenant) {
        Ok(response) => {
            let summary = if response.error.is_some() {
                "mcp tool call blocked by policy".to_string()
            } else {
                format!("mcp intercept: {} passed policy", request.method)
            };
            state.traces.record(TraceRecord {
                id: uuid::Uuid::new_v4(),
                created_at: chrono::Utc::now(),
                tenant,
                kind: "mcp.intercept".to_string(),
                summary,
            });
            Ok(Json(response))
        }
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": {
                    "type": "mcp_intercept_failed",
                    "message": error.to_string(),
                }
            })),
        )),
    }
}

/// `GET /v1/traces` — most recent recorded traces (in-memory store).
async fn list_traces(State(state): State<Arc<AppState>>) -> Json<Value> {
    tracing::info!(target: "trace_vault::traces", "GET /v1/traces");
    let query = TraceQuery {
        tenant: None,
        limit: 50,
    };
    let records = state.traces.query(&query);
    Json(json!({
        "count": records.len(),
        "traces": records,
    }))
}

/// `GET /v1/policies` — policy engine introspection (what is wired today).
async fn list_policies(State(state): State<Arc<AppState>>) -> Json<Value> {
    tracing::info!(target: "trace_vault::policies", "GET /v1/policies");
    Json(state.policy.describe())
}

/// Rough payload size for a single chat message (placeholder estimate).
fn count_message_chars(message: &Value) -> usize {
    message
        .get("content")
        .and_then(Value::as_str)
        .map(str::len)
        .unwrap_or_else(|| message.to_string().len())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let state = Arc::new(AppState {
        mock_upstream: cli.mock_upstream,
        policy: PolicyEngine::new(Arc::new(BudgetTracker::new(
            DEFAULT_TOKEN_BUDGET_MICROCENTS,
        ))),
        traces: Arc::new(InMemoryTraceStore::new()),
        mock: MockOpenAIUpstream::new(),
    });

    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/mcp/intercept", post(mcp_intercept))
        .route("/v1/traces", get(list_traces))
        .route("/v1/policies", get(list_policies))
        .with_state(state);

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
