//! `trace-vault-proxy` library facade: the policy engine, budget tracker,
//! MCP interception, and the axum router, shared by the binary and the
//! integration tests.

pub mod budget;
pub mod live_upstream;
pub mod mcp;
pub mod mock_upstream;
pub mod policy;
pub mod redact;
pub mod traces;

use crate::live_upstream::{LiveOpenAIUpstream, LiveUpstreamError};

/// Build step reported by `/health` and `/v1/policies` (plan §1.2, §1.6).
const PROXY_STEP: &str = "3-axum-proxy";

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::budget::{BudgetTracker, DEFAULT_TENANT, DEFAULT_TOKEN_BUDGET_MICROCENTS};
use crate::mcp::intercept as mcp_intercept_tool_call;
use crate::mcp::{JsonRpcRequest, JsonRpcResponse};
use crate::mock_upstream::MockOpenAIUpstream;
use crate::policy::PolicyEngine;
#[cfg(feature = "upstash")]
use crate::traces::upstash::UpstashTraceStore;
use crate::traces::{
    InMemoryTraceStore, SqlxTraceStore, TraceCursor, TraceQuery, TraceRecord, TraceStore,
    TraceVaultMeta,
};

/// Connection string echoed by `/health` and `/v1/policies` once the
/// credentials are stripped, so operators can confirm which backend is live
/// without ever publishing a password.
fn sanitized_store_url(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => match rest.find('@') {
            Some(at) => format!("{}://{}", scheme, &rest[at + 1..]),
            None => url.to_string(),
        },
        None => url.to_string(),
    }
}

/// Shared handler state.
pub struct AppState {
    /// True while `CHRONOS_MOCK_UPSTREAM` mock mode is active.
    pub mock_upstream: bool,
    /// Policy engine (secret scanner + compiled denylists + budget).
    pub policy: PolicyEngine,
    /// Trace store (in-memory until Step 3 swaps in SQLite/Neon).
    pub traces: Arc<dyn TraceStore>,
    /// Backend description reported by `/health` and `/v1/policies`.
    pub trace_store_backend: &'static str,
    /// Sanitized connection string of the trace store (`None` in-memory).
    pub trace_store_url: Option<String>,
    /// Deterministic mock OpenAI upstream.
    pub mock: MockOpenAIUpstream,
    /// Live OpenAI upstream, active only in `CHRONOS_MOCK_UPSTREAM=false`
    /// mode and only when `OPENAI_API_KEY` is configured.
    pub live: Option<LiveOpenAIUpstream>,
}

impl AppState {
    /// Step 2 default state: mock upstream, in-memory traces, default
    /// per-tenant budget.
    pub fn new_default() -> Self {
        Self::with_traces(Arc::new(InMemoryTraceStore::new()), "in_memory", None, None)
    }

    /// Assemble state over an explicit trace-store choice.
    fn with_traces(
        traces: Arc<dyn TraceStore>,
        backend: &'static str,
        url: Option<String>,
        live: Option<LiveOpenAIUpstream>,
    ) -> Self {
        Self {
            mock_upstream: true,
            policy: PolicyEngine::new(Arc::new(BudgetTracker::new(
                DEFAULT_TOKEN_BUDGET_MICROCENTS,
            ))),
            traces,
            trace_store_backend: backend,
            trace_store_url: url,
            mock: MockOpenAIUpstream::new(),
            live,
        }
    }

    /// Build state from the environment, selecting the trace store by
    /// priority (plan §2.6):
    ///
    /// 1. `DATABASE_URL` → `SqlxTraceStore` (SQLite or Postgres/Neon)
    /// 2. feature `upstash` + Upstash REST credentials → `UpstashTraceStore`
    /// 3. otherwise → `InMemoryTraceStore`
    pub async fn new_from_env(mock_upstream: bool) -> Self {
        // Live forwarding only exists when mock mode is off AND a key is present.
        let live = if mock_upstream {
            None
        } else {
            LiveOpenAIUpstream::from_env()
        };

        let mut state = match std::env::var("DATABASE_URL") {
            Ok(url) if !url.is_empty() => Self::open_sqlx_store(&url, live).await,
            _ => Self::from_upstash_or_memory(),
        };
        state.mock_upstream = mock_upstream;
        state
    }

    /// Build state over an explicit `DATABASE_URL` (SQLite or Postgres/Neon).
    ///
    /// Same selection, fallback and fallback-warning behaviour as the
    /// `DATABASE_URL` arm of [`Self::new_from_env`], but with the store
    /// pinned by the caller instead of the process environment. Exposed
    /// publicly so embedders — and the backend integration tests — can
    /// select a store deterministically without mutating the environment.
    pub async fn new_with_database_url(mock_upstream: bool, url: &str) -> Self {
        // Live forwarding only exists when mock mode is off AND a key is present.
        let live = if mock_upstream {
            None
        } else {
            LiveOpenAIUpstream::from_env()
        };
        let mut state = Self::open_sqlx_store(url, live).await;
        state.mock_upstream = mock_upstream;
        state
    }

    /// Open the sqlx trace store described by `url`, falling back to the
    /// in-memory store (with a warning) when the URL cannot be opened: the
    /// proxy must still serve either way (plan §2.6).
    async fn open_sqlx_store(url: &str, live: Option<LiveOpenAIUpstream>) -> Self {
        match SqlxTraceStore::new(url).await {
            Ok(store) => {
                let backend = store.dialect().as_str();
                tracing::info!(
                    target: "trace_vault::traces",
                    dialect = backend,
                    "trace store selected from DATABASE_URL"
                );
                Self::with_traces(
                    Arc::new(store),
                    backend,
                    Some(sanitized_store_url(url)),
                    live,
                )
            }
            Err(error) => {
                tracing::warn!(
                    target: "trace_vault::traces",
                    error = %error,
                    "DATABASE_URL could not be opened; falling back to the in-memory trace store"
                );
                Self::new_default()
            }
        }
    }

    /// Priority 2 and 3 of the store selection ladder (feature-gated arm
    /// compiled out of the default build).
    fn from_upstash_or_memory() -> Self {
        #[cfg(feature = "upstash")]
        if let Some(store) = UpstashTraceStore::from_env() {
            let url = sanitized_store_url(store.base_url());
            tracing::info!(
                target: "trace_vault::traces",
                "upstash trace store selected from the environment"
            );
            return Self::with_traces(Arc::new(store), "upstash", Some(url), None);
        }
        Self::new_default()
    }

    /// The `trace_store` object served by `/v1/policies`.
    pub fn trace_store_info(&self) -> Value {
        json!({
            "backend": self.trace_store_backend,
            "url": self.trace_store_url,
        })
    }

    /// The `trace_store` string served by `/health`.
    pub fn trace_store_name(&self) -> &'static str {
        self.trace_store_backend
    }
}

/// Build the proxy router over `state`.
pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/mcp/intercept", post(mcp_intercept))
        .route("/v1/traces", get(list_traces))
        .route("/v1/policies", get(list_policies))
        .with_state(state)
}

/// Which upstream serves a chat completion.
enum Upstream {
    /// Deterministic local mock (zero cost, no network).
    Mock,
    /// Live OpenAI-compatible upstream.
    Live(LiveOpenAIUpstream),
}

impl Upstream {
    /// Produce the completion response (mock) or forward it live.
    async fn complete(&self, request: &Value) -> Result<Value, LiveUpstreamError> {
        match self {
            Self::Mock => Ok(MockOpenAIUpstream::new().respond(request)),
            Self::Live(live) => live.chat_completions(request).await,
        }
    }
}

/// `GET /health` — liveness plus the current mode, build step, and trace
/// store backend (exercises `AppState` construction + backend detection).
async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    tracing::info!(target: "trace_vault::health", "GET /health");
    Json(json!({
        "status": "ok",
        "service": "trace-vault-proxy",
        "mock_upstream": state.mock_upstream,
        "step": PROXY_STEP,
        "trace_store": state.trace_store_name(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

/// `POST /v1/chat/completions` — mock-mode completion with redaction scan,
/// real per-model budget enforcement, and trace recording. Live upstream
/// forwarding lands in Step 3.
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

    // Model defaults to the deterministic mock when the request omits it.
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("mock")
        .to_string();

    // Prompt-token estimate from the messages (4 chars ≈ 1 token).
    let prompt_tokens: u64 = body
        .get("messages")
        .and_then(Value::as_array)
        .map(|messages| messages.iter().map(count_message_tokens).sum())
        .unwrap_or(0)
        .max(1);

    // Secret redaction scan over the request payload.
    let payload_text = body.to_string();
    let report = state.policy.redact(&payload_text);
    tracing::info!(
        target: "trace_vault::redact",
        matches = report.matches.len(),
        "secret scan complete"
    );

    // Resolve the upstream before spending any budget: mock mode uses the
    // deterministic local upstream, live mode needs a configured client, and
    // neither means an honest 501 (never a panic, plan §6).
    let upstream = if state.mock_upstream {
        Upstream::Mock
    } else {
        match &state.live {
            Some(live) => Upstream::Live(live.clone()),
            None => {
                return Err((
                    StatusCode::NOT_IMPLEMENTED,
                    Json(json!({
                        "error": {
                            "type": "not_implemented",
                            "message": "live upstream forwarding requires OPENAI_API_KEY; run with CHRONOS_MOCK_UPSTREAM=true",
                        }
                    })),
                ));
            }
        }
    };

    // Enforce the per-tenant budget with real model pricing: the prompt
    // tokens are priced before the request proceeds (completion-token
    // reconciliation lands in Step 3 with the live upstream usage data).
    if let Err(exceeded) =
        state
            .policy
            .budget()
            .check_and_consume(&tenant, &model, prompt_tokens, 0)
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

    // Forward (or answer locally), then reconcile the completion tokens
    // against the budget using the usage the upstream actually reported.
    let mut response = match upstream.complete(&body).await {
        Ok(response) => response,
        Err(error) => {
            let status = error.status_code();
            tracing::warn!(
                target: "trace_vault::chat",
                %status,
                error = %error,
                "upstream failure"
            );
            return Err((
                status,
                Json(json!({
                    "error": {
                        "type": if status == StatusCode::UNAUTHORIZED {
                            "upstream_unauthorized"
                        } else if status == StatusCode::TOO_MANY_REQUESTS {
                            "upstream_rate_limited"
                        } else {
                            "upstream_error"
                        },
                        "message": error.to_string(),
                    }
                })),
            ));
        }
    };

    let completion_tokens = response
        .get("usage")
        .and_then(|usage| usage.get("completion_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    // Post-flight reconciliation: charge the real completion tokens. An
    // overage must never fail a response the caller already received — it is
    // logged and recorded in the trace metadata instead (plan §3.3).
    let overage_microcents =
        match state
            .policy
            .budget()
            .check_and_consume(&tenant, &model, 0, completion_tokens)
        {
            Ok(()) => 0,
            Err(exceeded) => {
                tracing::warn!(
                    target: "trace_vault::budget",
                    tenant = %tenant,
                    consumed_microcents = exceeded.consumed_microcents,
                    requested_microcents = exceeded.requested_microcents,
                    limit_microcents = exceeded.limit_microcents,
                    "budget reconciliation overage; response not failed"
                );
                exceeded.requested_microcents
            }
        };

    let trace = TraceRecord::new(
        tenant.clone(),
        "chat.completions",
        format!(
            "chat completion via {}",
            if state.mock_upstream { "mock" } else { "live" }
        ),
    );
    let trace_id = trace.id;
    let total_cost_microcents =
        BudgetTracker::compute_cost(&model, prompt_tokens, completion_tokens).unwrap_or(0);

    response["tracevault"] = json!({
        "tenant": tenant,
        "model": model,
        "secret_matches_redacted": report.matches.len(),
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_cost_microcents": total_cost_microcents,
        "trace_id": trace_id.to_string(),
    });

    state
        .traces
        .record(TraceRecord {
            tracevault_meta: TraceVaultMeta::chat(
                &model,
                report.matches.len(),
                prompt_tokens,
                completion_tokens,
                total_cost_microcents,
            )
            .with_budget_overage_microcents(overage_microcents),
            ..trace
        })
        .await;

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
        Ok(mut response) => {
            let summary = if response.error.is_some() {
                "mcp tool call blocked by policy".to_string()
            } else {
                format!("mcp intercept: {} passed policy", request.method)
            };

            // The trace id is minted here (not in mcp::intercept) so the
            // response carries the id of the record it will be correlated
            // against in GET /v1/traces (plan §3, Step 3 enhancement).
            let trace_id = uuid::Uuid::new_v4();
            if let Some(result) = response.result.as_mut() {
                result["trace_id"] = json!(trace_id.to_string());
            }
            if let Some(error) = response.error.as_mut() {
                if let Some(data) = error.data.as_mut() {
                    data["trace_id"] = json!(trace_id.to_string());
                } else {
                    error.data = Some(json!({ "trace_id": trace_id.to_string() }));
                }
            }

            state
                .traces
                .record(TraceRecord {
                    id: trace_id,
                    created_at: chrono::Utc::now(),
                    tenant,
                    kind: "mcp.intercept".to_string(),
                    summary,
                    tracevault_meta: TraceVaultMeta::default(),
                })
                .await;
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

/// Default number of traces returned by `/v1/traces` (plan §1.5).
const DEFAULT_TRACE_LIMIT: usize = 50;

/// Maximum `limit` accepted by `/v1/traces` (plan §1.5).
const MAX_TRACE_LIMIT: usize = 200;

/// Query parameters of `GET /v1/traces`.
#[derive(Debug, Deserialize)]
struct TracesParams {
    /// Restrict to one tenant; absent means every tenant.
    tenant: Option<String>,
    /// Page size (1–200, default 50).
    limit: Option<usize>,
    /// Opaque composite cursor from a previous page.
    cursor: Option<String>,
}

/// `GET /v1/traces` — newest-first trace listing with tenant filter and
/// composite pagination cursor. The cursor is opaque base64
/// (`created_at_ms|id`): the id alone is not chronological, so both parts
/// are needed to page deterministically (plan §1.5 and §6).
async fn list_traces(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<TracesParams>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    tracing::info!(
        target: "trace_vault::traces",
        tenant = ?params.tenant,
        limit = ?params.limit,
        cursor = ?params.cursor,
        "GET /v1/traces"
    );

    let limit = match params.limit.unwrap_or(DEFAULT_TRACE_LIMIT) {
        0 => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": {
                        "type": "invalid_limit",
                        "message": "limit must be at least 1",
                    }
                })),
            ));
        }
        limit if limit > MAX_TRACE_LIMIT => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": {
                        "type": "invalid_limit",
                        "message": format!("limit must not exceed {MAX_TRACE_LIMIT}"),
                    }
                })),
            ));
        }
        limit => limit,
    };

    let mut query = TraceQuery::new(limit);
    if let Some(tenant) = params.tenant {
        query = query.with_tenant(tenant);
    }
    let cursor = match params.cursor.as_deref() {
        Some(cursor) => match TraceCursor::decode(cursor) {
            Some(cursor) => Some(cursor),
            None => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": {
                            "type": "invalid_cursor",
                            "message": "cursor is not a TraceVault pagination cursor",
                        }
                    })),
                ));
            }
        },
        None => None,
    };
    if let Some(cursor) = &cursor {
        query = query.with_cursor(cursor);
    }

    let records = state.traces.query(&query).await;
    // A page that filled up may have an older neighbour to serve, so the
    // cursor is the last returned record; a short page ends the walk.
    let next_cursor = if records.len() == limit {
        records
            .last()
            .map(|record| TraceCursor::new(record.created_at, record.id).encode())
    } else {
        None
    };

    Ok(Json(json!({
        "count": records.len(),
        "next_cursor": next_cursor,
        "traces": records,
    })))
}

/// `GET /v1/policies` — policy engine introspection (what is wired today),
/// plus the active trace store backend.
async fn list_policies(State(state): State<Arc<AppState>>) -> Json<Value> {
    tracing::info!(target: "trace_vault::policies", "GET /v1/policies");
    let mut described = state.policy.describe();
    described["step"] = json!(PROXY_STEP);
    described["trace_store"] = state.trace_store_info();
    Json(described)
}

/// Token estimate for a single chat message (4 chars ≈ 1 token, minimum 1).
fn count_message_tokens(message: &Value) -> u64 {
    let chars = message
        .get("content")
        .and_then(Value::as_str)
        .map(str::len)
        .unwrap_or_else(|| message.to_string().len());
    (chars as u64 / 4).max(1)
}
