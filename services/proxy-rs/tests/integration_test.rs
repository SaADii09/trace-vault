//! End-to-end integration tests for the TraceVault proxy (Step 2 + Step 3).
//!
//! Each test spawns the real axum router on an ephemeral loopback port and
//! drives it over HTTP with `reqwest` (already a main dependency — no new
//! dev-dependencies). Every test gets a fresh `AppState`, so per-tenant
//! budgets never leak between tests.

use std::sync::Arc;

use reqwest::Client;
use serde_json::{json, Value};

use trace_vault_proxy::{build_router, AppState};

/// Spawn the axum app on an ephemeral port; returns a client + base URL.
async fn spawn_app() -> (Client, String) {
    spawn_app_with_state(Arc::new(AppState::new_default())).await
}

/// Spawn the axum app over an explicit `AppState` (used by the tests that
/// need a non-default backend, e.g. a real SQLite trace store).
async fn spawn_app_with_state(state: Arc<AppState>) -> (Client, String) {
    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("server task failed");
    });
    (Client::new(), base_url)
}

/// Build an `AppState` from the environment, then force mock mode off so the
/// `CHRONOS_MOCK_UPSTREAM=false` path is exercised without touching any real
/// credential (no `OPENAI_API_KEY` in the test environment).
async fn live_mode_state() -> Arc<AppState> {
    let mut state = AppState::new_from_env(false).await;
    state.mock_upstream = false;
    Arc::new(state)
}

/// A gpt-4o chat request whose prompt prices at exactly 250,000 µ¢
/// (4000 chars ≈ 1000 tokens × 250,000 µ¢/1K).
fn gpt4o_request(content: &str) -> Value {
    json!({
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": content}],
    })
}

#[tokio::test]
async fn test_health_endpoint() {
    let (client, base) = spawn_app().await;
    let body: Value = client
        .get(format!("{base}/health"))
        .send()
        .await
        .expect("health request")
        .json()
        .await
        .expect("health json");
    assert_eq!(body["status"], "ok");
    assert_eq!(body["service"], "trace-vault-proxy");
    assert_eq!(body["mock_upstream"], true);
    assert_eq!(body["step"], "3-axum-proxy");
    assert_eq!(body["trace_store"], "in_memory");
}

#[tokio::test]
async fn test_chat_completions_mock_redaction() {
    let (client, base) = spawn_app().await;
    let body: Value = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&json!({
            "model": "mock",
            "messages": [{
                "role": "user",
                "content": "my key is sk-4fG9xK2mPq7RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVvWxYz1a please",
            }],
        }))
        .send()
        .await
        .expect("chat request")
        .json()
        .await
        .expect("chat json");
    assert_eq!(body["object"], "chat.completion");
    assert_eq!(body["tracevault"]["secret_matches_redacted"], 1);
    assert!(body["usage"]["prompt_tokens"].as_u64().unwrap() > 0);
    assert_eq!(body["tracevault"]["model"], "mock");
}

#[tokio::test]
async fn test_chat_completions_budget_enforcement() {
    let (client, base) = spawn_app().await;
    // Each request consumes 250,000 µ¢ of the 1,000,000 µ¢ default ceiling,
    // so the 5th request must cross it and answer 429.
    let mut saw_429 = false;
    for i in 0..10 {
        let response = client
            .post(format!("{base}/v1/chat/completions"))
            .json(&gpt4o_request(&"x".repeat(4000)))
            .send()
            .await
            .expect("chat request");
        let status = response.status().as_u16();
        if status == 429 {
            assert_eq!(i, 4, "429 must land exactly on the 5th request");
            let body: Value = response.json().await.expect("429 json");
            assert_eq!(body["error"]["type"], "budget_exceeded");
            assert_eq!(body["error"]["tenant"], "local");
            saw_429 = true;
            break;
        }
        assert_eq!(status, 200, "requests before the ceiling must succeed");
    }
    assert!(saw_429, "budget enforcement must eventually answer 429");
}

#[tokio::test]
async fn test_mcp_intercept_tool_call_allowed() {
    let (client, base) = spawn_app().await;
    let body: Value = client
        .post(format!("{base}/v1/mcp/intercept"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": "abc",
            "method": "tools/call",
            "params": {
                "name": "read_file",
                "arguments": {"path": "/tmp/data.txt"},
            },
        }))
        .send()
        .await
        .expect("mcp request")
        .json()
        .await
        .expect("mcp json");
    assert!(body["error"].is_null());
    assert_eq!(body["result"]["policy_decision"], "allow");
}

#[tokio::test]
async fn test_mcp_intercept_tool_call_blocked() {
    let (client, base) = spawn_app().await;
    let body: Value = client
        .post(format!("{base}/v1/mcp/intercept"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "run_shell_command",
                "arguments": {"command": "rm -rf /"},
            },
        }))
        .send()
        .await
        .expect("mcp request")
        .json()
        .await
        .expect("mcp json");
    assert_eq!(body["error"]["code"], -32603);
    let reasons = body["error"]["data"]["reasons"]
        .as_array()
        .expect("reasons array");
    assert!(!reasons.is_empty());
}

#[tokio::test]
async fn test_policies_introspection() {
    let (client, base) = spawn_app().await;
    let body: Value = client
        .get(format!("{base}/v1/policies"))
        .send()
        .await
        .expect("policies request")
        .json()
        .await
        .expect("policies json");
    assert_eq!(body["step"], "3-axum-proxy");
    assert_eq!(body["redaction"]["scanner_patterns"], 14);
    assert_eq!(body["redaction"]["entropy_enabled"], true);
    assert_eq!(body["denylist"]["shell_rules"], 5);
    assert_eq!(body["denylist"]["sql_rules"], 4);
    assert_eq!(body["denylist"]["tool_call_rules"], 4);
    assert!(body["budget"]["limit_microcents"].is_number());
}

#[tokio::test]
async fn test_traces_recorded() {
    let (client, base) = spawn_app().await;
    let status = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&json!({
            "model": "mock",
            "messages": [{"role": "user", "content": "record me"}],
        }))
        .send()
        .await
        .expect("chat request")
        .status();
    assert_eq!(status.as_u16(), 200);

    let traces: Value = client
        .get(format!("{base}/v1/traces"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    assert!(traces["count"].as_u64().unwrap() >= 1);
    assert_eq!(traces["traces"][0]["kind"], "chat.completions");
    assert_eq!(traces["traces"][0]["tenant"], "local");
}

#[tokio::test]
async fn test_tenant_isolation_budget() {
    let (client, base) = spawn_app().await;
    // tenant-a exhausts the default 1,000,000 µ¢ ceiling (4 × 250,000 µ¢),
    // while tenant-b keeps its own untouched counter.
    for i in 0..5 {
        let response = client
            .post(format!("{base}/v1/chat/completions"))
            .header("x-tracevault-tenant", "tenant-a")
            .json(&gpt4o_request(&"y".repeat(4000)))
            .send()
            .await
            .expect("tenant-a request");
        let status = response.status().as_u16();
        if i < 4 {
            assert_eq!(status, 200, "tenant-a spends 1-4 must succeed");
        } else {
            assert_eq!(status, 429, "tenant-a spend 5 must hit the ceiling");
        }
    }
    let response = client
        .post(format!("{base}/v1/chat/completions"))
        .header("x-tracevault-tenant", "tenant-b")
        .json(&gpt4o_request(&"y".repeat(4000)))
        .send()
        .await
        .expect("tenant-b request");
    assert_eq!(
        response.status().as_u16(),
        200,
        "tenant-b unaffected by tenant-a"
    );
}

// ---------------------------------------------------------------------------
// Step 3 — budget reconciliation, pagination, live upstream, correlation ids
// ---------------------------------------------------------------------------

/// 200, and the recorded trace carries the real completion-token cost.
#[tokio::test]
async fn test_chat_completions_reconciliation_success() {
    let (client, base) = spawn_app().await;
    let response = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&json!({
            "model": "gpt-4o-mini",
            "messages": [{"role": "user", "content": "reconcile me"}],
        }))
        .send()
        .await
        .expect("chat request");
    assert_eq!(response.status().as_u16(), 200);

    let body: Value = response.json().await.expect("chat json");
    // tracevault metadata is extended (not rewritten): the new fields are
    // additive alongside the Step 2 ones.
    assert!(body["tracevault"]["completion_tokens"].as_u64().unwrap() > 0);
    assert!(
        body["tracevault"]["total_cost_microcents"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(body["tracevault"]["trace_id"].is_string());

    let traces: Value = client
        .get(format!("{base}/v1/traces"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    let trace = &traces["traces"][0];
    assert_eq!(trace["kind"], "chat.completions");
    assert_eq!(
        trace["tracevault_meta"]["budget_overage_microcents"], 0,
        "a request inside the ceiling must reconcile cleanly"
    );
    assert_eq!(
        trace["tracevault_meta"]["completion_tokens"], body["tracevault"]["completion_tokens"],
        "the trace must record the completion tokens the upstream reported"
    );
}

/// 200 even when the post-flight reconciliation cannot fit: the caller
/// already received the completion, and the overage must be recorded on the
/// trace instead of failing the response (plan §3.3).
#[tokio::test]
async fn test_chat_completions_reconciliation_overage() {
    let (client, base) = spawn_app().await;
    // gpt-4o prices a 1000-token prompt at 250k µ¢ and a 1000-token
    // completion at 1000k µ¢, so the very first request crosses the 1M µ¢
    // default ceiling during the completion reconciliation.
    let response = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&gpt4o_request(&"z".repeat(4000)))
        .send()
        .await
        .expect("chat request");
    assert_eq!(
        response.status().as_u16(),
        200,
        "an overage must never fail a response the caller already received"
    );
    let body: Value = response.json().await.expect("chat json");
    assert!(body["usage"]["completion_tokens"].as_u64().unwrap() > 0);

    let traces: Value = client
        .get(format!("{base}/v1/traces"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    let overage = traces["traces"][0]["tracevault_meta"]["budget_overage_microcents"]
        .as_u64()
        .expect("overage must be recorded");
    assert!(
        overage > 0,
        "the unchargeable micro-cents must be recorded, got {overage}"
    );
}

/// Mock mode off with no `OPENAI_API_KEY` configured must answer an honest
/// 501 (never a panic) — plan §1.3 and §6.
#[tokio::test]
async fn test_chat_completions_live_upstream_501() {
    let (client, base) = spawn_app_with_state(live_mode_state().await).await;
    let response = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&gpt4o_request("live please"))
        .send()
        .await
        .expect("chat request");
    assert_eq!(response.status().as_u16(), 501);
    let body: Value = response.json().await.expect("501 json");
    assert_eq!(body["error"]["type"], "not_implemented");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("OPENAI_API_KEY"),
        "the message must name the missing credential"
    );
}

/// 15 records paged at `limit=5` must walk exactly three pages with no
/// repeats, and the cursor must be opaque (not a bare uuid).
#[tokio::test]
async fn test_traces_pagination_cursor() {
    let (client, base) = spawn_app().await;
    for i in 0..15 {
        let status = client
            .post(format!("{base}/v1/chat/completions"))
            .json(&json!({
                "model": "mock",
                "messages": [{"role": "user", "content": format!("page {i}")}],
            }))
            .send()
            .await
            .expect("chat request")
            .status();
        assert_eq!(status.as_u16(), 200);
    }

    let mut seen: Vec<String> = Vec::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0usize;
    loop {
        let url = match &cursor {
            Some(cursor) => format!("{base}/v1/traces?limit=5&cursor={cursor}"),
            None => format!("{base}/v1/traces?limit=5"),
        };
        let page: Value = client
            .get(&url)
            .send()
            .await
            .expect("traces request")
            .json()
            .await
            .expect("traces json");
        let traces = page["traces"].as_array().expect("traces array").clone();
        if traces.is_empty() {
            // A page that filled up always advertises a cursor, so the last
            // full page is followed by exactly one empty page: that is the
            // natural end of the walk, not an error.
            assert!(
                page["next_cursor"].is_null(),
                "an empty page must end the walk"
            );
            break;
        }
        for trace in &traces {
            let id = trace["id"].as_str().expect("trace id").to_string();
            assert!(!seen.contains(&id), "record {id} returned twice");
            seen.push(id);
        }
        pages += 1;
        match page["next_cursor"].as_str() {
            Some(next) => {
                cursor = Some(next.to_string());
                assert!(
                    !next.contains('-'),
                    "the cursor must be opaque base64, not a bare uuid: {next}"
                );
            }
            None => break,
        }
        assert!(pages <= 10, "pagination must terminate");
    }

    assert_eq!(pages, 3, "15 records at limit 5 = 3 pages");
    assert_eq!(seen.len(), 15, "pagination must cover every record");
}

/// The tenant filter must restrict the listing to one tenant.
#[tokio::test]
async fn test_traces_tenant_filter() {
    let (client, base) = spawn_app().await;
    for tenant in ["tenant-a", "tenant-b", "tenant-a"] {
        let status = client
            .post(format!("{base}/v1/chat/completions"))
            .header("x-tracevault-tenant", tenant)
            .json(&json!({
                "model": "mock",
                "messages": [{"role": "user", "content": format!("hi {tenant}")}],
            }))
            .send()
            .await
            .expect("chat request")
            .status();
        assert_eq!(status.as_u16(), 200);
    }

    let filtered: Value = client
        .get(format!("{base}/v1/traces?tenant=tenant-a"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    let traces = filtered["traces"].as_array().expect("traces array");
    assert_eq!(traces.len(), 2, "only tenant-a records match");
    assert!(traces.iter().all(|t| t["tenant"] == "tenant-a"));

    let all: Value = client
        .get(format!("{base}/v1/traces"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    assert_eq!(
        all["traces"].as_array().expect("traces array").len(),
        3,
        "no filter matches every tenant"
    );
}

/// Every chat trace must carry the TraceVault metadata block.
#[tokio::test]
async fn test_traces_tracevault_meta_populated() {
    let (client, base) = spawn_app().await;
    let status = client
        .post(format!("{base}/v1/chat/completions"))
        .json(&json!({
            "model": "mock",
            "messages": [{"role": "user", "content": "meta please"}],
        }))
        .send()
        .await
        .expect("chat request")
        .status();
    assert_eq!(status.as_u16(), 200);

    let traces: Value = client
        .get(format!("{base}/v1/traces"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    let meta = &traces["traces"][0]["tracevault_meta"];
    assert!(meta.is_object(), "tracevault_meta must be present");
    assert_eq!(meta["model"], "mock");
    assert!(meta["prompt_tokens"].as_u64().unwrap() > 0);
    assert!(meta["completion_tokens"].as_u64().unwrap() > 0);
    assert!(meta["total_cost_microcents"].is_number());
    assert_eq!(meta["budget_overage_microcents"], 0);
}

/// An allowed MCP tool call must carry the trace id it was recorded under,
/// in both the result and the error payloads.
#[tokio::test]
async fn test_mcp_intercept_includes_trace_id() {
    let (client, base) = spawn_app().await;
    let allowed: Value = client
        .post(format!("{base}/v1/mcp/intercept"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": "allowed-1",
            "method": "tools/call",
            "params": {
                "name": "read_file",
                "arguments": {"path": "/tmp/data.txt"},
            },
        }))
        .send()
        .await
        .expect("mcp request")
        .json()
        .await
        .expect("mcp json");
    let allowed_trace_id = allowed["result"]["trace_id"]
        .as_str()
        .expect("allowed result must carry a trace_id")
        .to_string();
    assert_eq!(allowed["result"]["policy_decision"], "allow");

    let blocked: Value = client
        .post(format!("{base}/v1/mcp/intercept"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 42,
            "method": "tools/call",
            "params": {
                "name": "run_shell_command",
                "arguments": {"command": "rm -rf /"},
            },
        }))
        .send()
        .await
        .expect("mcp request")
        .json()
        .await
        .expect("mcp json");
    let blocked_trace_id = blocked["error"]["data"]["trace_id"]
        .as_str()
        .expect("blocked error data must carry a trace_id")
        .to_string();
    assert_eq!(blocked["error"]["code"], -32603);
    assert_ne!(
        allowed_trace_id, blocked_trace_id,
        "each intercept records its own trace"
    );

    // Both ids must resolve to recorded traces.
    let traces: Value = client
        .get(format!("{base}/v1/traces"))
        .send()
        .await
        .expect("traces request")
        .json()
        .await
        .expect("traces json");
    let recorded: Vec<&str> = traces["traces"]
        .as_array()
        .expect("traces array")
        .iter()
        .map(|t| t["id"].as_str().expect("trace id"))
        .collect();
    assert!(recorded.contains(&allowed_trace_id.as_str()));
    assert!(recorded.contains(&blocked_trace_id.as_str()));
}

/// `/health` must report the backend that actually opened: an in-process
/// SQLite database reports `sqlite`, not `in_memory`.
#[tokio::test]
async fn test_health_shows_trace_store_backend() {
    let (client, base) = spawn_app_with_state(Arc::new(
        AppState::new_with_database_url(true, "sqlite::memory:").await,
    ))
    .await;
    let body: Value = client
        .get(format!("{base}/health"))
        .send()
        .await
        .expect("health request")
        .json()
        .await
        .expect("health json");
    assert_eq!(body["status"], "ok");
    assert_eq!(
        body["trace_store"], "sqlite",
        "DATABASE_URL=sqlite::memory: selects the sqlx SQLite store"
    );
    assert_eq!(body["step"], "3-axum-proxy");
}

/// `/v1/policies` must introspect both the policy engine and the trace store.
#[tokio::test]
async fn test_policies_includes_trace_store_info() {
    let (client, base) = spawn_app().await;
    let body: Value = client
        .get(format!("{base}/v1/policies"))
        .send()
        .await
        .expect("policies request")
        .json()
        .await
        .expect("policies json");
    assert_eq!(body["step"], "3-axum-proxy");
    assert_eq!(body["redaction"]["scanner_patterns"], 14);
    assert_eq!(body["trace_store"]["backend"], "in_memory");
    assert!(
        body["trace_store"]["url"].is_null(),
        "the in-memory store has no connection string"
    );
}
