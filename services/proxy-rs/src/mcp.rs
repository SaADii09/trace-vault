//! MCP JSON-RPC 2.0 envelope types + interception stub (Step 1 scaffold).
//!
//! [`intercept`] is an honest `unimplemented!()` until Step 2 wires
//! tool-call policy evaluation into `policy::PolicyEngine`. The envelope
//! types are final and used by the proxy handler now.

use serde::{Deserialize, Serialize};
use serde_json::Value;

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

/// Intercept an MCP tool call and apply policy decisions.
///
/// Deliberately not implemented: tool-call policy evaluation lands in
/// Step 2 (STEPS.md), wired through `policy::PolicyEngine::evaluate`.
#[allow(dead_code)]
pub fn intercept(_request: &JsonRpcRequest) -> anyhow::Result<JsonRpcResponse> {
    unimplemented!("MCP tool-call policy interception lands in Step 2 (STEPS.md)")
}
