//! End-to-end integration tests for the TraceVault proxy (Step 2).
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
    let app = build_router(Arc::new(AppState::new_default()));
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
