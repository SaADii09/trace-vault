//! MCP JSON-RPC 2.0 envelope types + policy interception (Step 2).
//!
//! [`intercept`] evaluates `tools/call` requests through
//! `policy::PolicyEngine::evaluate`: allowed calls return a
//! `policy_decision` result, blocked calls return a JSON-RPC `-32603`
//! error carrying the policy reasons. Non-tool methods pass through
//! untouched (live MCP upstream forwarding lands in Step 3).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::policy::{PolicyEngine, PolicyRequest};

/// JSON-RPC request id (string, integer, or null).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcId {
    /// Absent / `null` id (notifications).
    #[default]
    Null,
    /// String id.
    String(String),
    /// Integer id.
    Number(i64),
}

/// A JSON-RPC 2.0 request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    /// Protocol version, always `"2.0"`.
    pub jsonrpc: String,
    /// Request id; defaults to null for notifications.
    #[serde(default)]
    pub id: JsonRpcId,
    /// Method being invoked.
    pub method: String,
    /// Optional params object/array.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// A JSON-RPC 2.0 error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    /// Error code (JSON-RPC reserved range or app-defined).
    pub code: i64,
    /// Short error description.
    pub message: String,
    /// Optional structured error data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// A JSON-RPC 2.0 response (exactly one of `result` / `error`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    /// Protocol version, always `"2.0"`.
    pub jsonrpc: String,
    /// Id mirrored from the request.
    pub id: JsonRpcId,
    /// Result payload on success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Error object on failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

/// JSON-RPC application error code used for policy blocks.
pub const POLICY_BLOCKED_ERROR_CODE: i64 = -32603;

/// Intercept an MCP request and apply policy decisions.
///
/// - Non-`tools/call` methods pass through untouched.
/// - `tools/call`: the tool name comes from `params.name`; the serialized
///   params become the policy payload. Allowed calls answer with
///   `result: {"policy_decision": "allow", "reasons": [...]}`; blocked
///   calls answer with JSON-RPC error `-32603` and
///   `data: {"reasons": [...]}`.
/// - Malformed params are treated as a policy no-match (allow) with a log.
pub fn intercept(
    request: &JsonRpcRequest,
    policy: &PolicyEngine,
    tenant: &str,
) -> anyhow::Result<JsonRpcResponse> {
    if request.method != "tools/call" {
        return Ok(JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id: request.id.clone(),
            result: Some(serde_json::json!({"passed_through": true})),
            error: None,
        });
    }

    let tool_name = request
        .params
        .as_ref()
        .and_then(|params| params.get("name"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let payload = request
        .params
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default();

    let policy_request = PolicyRequest {
        tenant: tenant.to_string(),
        tool_name,
        payload,
    };
    let decision = policy.evaluate(&policy_request);

    if decision.allow {
        Ok(JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id: request.id.clone(),
            result: Some(serde_json::json!({
                "policy_decision": "allow",
                "reasons": decision.reasons,
            })),
            error: None,
        })
    } else {
        tracing::info!(
            target: "trace_vault::mcp",
            method = %request.method,
            reasons = ?decision.reasons,
            "MCP tool call blocked by policy"
        );
        Ok(JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id: request.id.clone(),
            result: None,
            error: Some(JsonRpcError {
                code: POLICY_BLOCKED_ERROR_CODE,
                message: "tool call blocked by TraceVault policy".to_string(),
                data: Some(serde_json::json!({"reasons": decision.reasons})),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{BudgetTracker, DEFAULT_TOKEN_BUDGET_MICROCENTS};
    use crate::policy::PolicyEngine;
    use std::sync::Arc;

    fn engine() -> PolicyEngine {
        PolicyEngine::new(Arc::new(BudgetTracker::new(
            DEFAULT_TOKEN_BUDGET_MICROCENTS,
        )))
    }

    fn rpc_request(method: &str, params: Value) -> JsonRpcRequest {
        JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: JsonRpcId::Number(7),
            method: method.to_string(),
            params: Some(params),
        }
    }

    #[test]
    fn test_intercept_passthrough_non_tools_call() {
        let response = intercept(
            &rpc_request("resources/list", serde_json::json!({})),
            &engine(),
            "local",
        )
        .expect("passthrough must not error");
        assert_eq!(
            response.result,
            Some(serde_json::json!({"passed_through": true}))
        );
        assert!(response.error.is_none());
        assert_eq!(response.id, JsonRpcId::Number(7));
    }

    #[test]
    fn test_intercept_tool_call_allowed() {
        let response = intercept(
            &rpc_request(
                "tools/call",
                serde_json::json!({
                    "name": "read_file",
                    "arguments": {"path": "/tmp/data.txt"},
                }),
            ),
            &engine(),
            "local",
        )
        .expect("allowed call must not error");
        assert_eq!(
            response.result,
            Some(serde_json::json!({"policy_decision": "allow", "reasons": []}))
        );
        assert!(response.error.is_none());
    }

    #[test]
    fn test_intercept_tool_call_blocked() {
        let response = intercept(
            &rpc_request(
                "tools/call",
                serde_json::json!({
                    "name": "run_shell_command",
                    "arguments": {"command": "rm -rf /"},
                }),
            ),
            &engine(),
            "local",
        )
        .expect("blocked call still answers, with a JSON-RPC error");
        let error = response.error.expect("blocked call must carry an error");
        assert_eq!(error.code, POLICY_BLOCKED_ERROR_CODE);
        let reasons = error
            .data
            .expect("block must carry reasons")
            .get("reasons")
            .and_then(Value::as_array)
            .expect("reasons array")
            .clone();
        assert!(!reasons.is_empty());
        assert!(response.result.is_none());
    }
}
