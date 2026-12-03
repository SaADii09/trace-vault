"""MCP JSON-RPC 2.0 envelope interception (Step 4 port of services/proxy-rs/src/mcp.rs).

- Non-`tools/call` methods pass through untouched.
- `tools/call`: tool name extracted from `params.name`; policy evaluation;
  allowed calls return result with policy_decision + reasons; blocked calls
  return JSON-RPC error -32603 with data.reasons + trace_id.
- Malformed params are treated as a policy no-match (allow) with a log.
"""

from __future__ import annotations

import json
import threading
from typing import Any, Optional

from app.services.policy_engine import (
    PolicyEngine,
    PolicyRequest,
    PolicyDecision,
    scanner,
)

# ---------------------------------------------------------------------------
# JSON-RPC models (mirroring the Rust types)
# ---------------------------------------------------------------------------

class JsonRpcId:
    """JSON-RPC request id (string, integer, or null)."""

    def __init__(self, value: Any = None):
        self.value = value

    def __eq__(self, other):
        if other is None:
            return self.value is None
        return self.value == other.value

    def __repr__(self):
        return f"JsonRpcId({self.value!r})"


class JsonRpcRequest:
    """A JSON-RPC 2.0 request."""
    def __init__(self, jsonrpc: str, method: str, id: Any = None, params: Optional[dict] = None):
        self.jsonrpc = jsonrpc
        self.method = method
        self.id = id if id is not None else JsonRpcId(None)
        self.params = params if params is not None else None


class JsonRpcError:
    """A JSON-RPC 2.0 error object."""
    def __init__(self, code: int, message: str, data: Optional[dict] = None):
        self.code = code
        self.message = message
        self.data = data


class JsonRpcResponse:
    """A JSON-RPC 2.0 response (exactly one of result / error)."""
    def __init__(self, jsonrpc: str, id: Any, result: Optional[dict] = None, error: Optional[JsonRpcError] = None):
        self.jsonrpc = jsonrpc
        self.id = id
        self.result = result
        self.error = error


POLICY_BLOCKED_ERROR_CODE: int = -32603


def _extract_tool_name(params: Optional[dict]) -> Optional[str]:
    """Extract the tool name from params.name."""
    if params is None:
        return None
    return params.get("name")


def _build_payload(params: Optional[dict]) -> str:
    """Build the payload string from params (serialized JSON)."""
    if params is None:
        return ""
    return json.dumps(params)


def _make_tool_request(tenant: str, tool_name: Optional[str], payload: str) -> PolicyRequest:
    """Build a PolicyRequest for engine evaluation."""
    return PolicyRequest(tenant=tenant, tool_name=tool_name, payload=payload)


def intercept(request: JsonRpcRequest, policy: PolicyEngine, tenant: str) -> JsonRpcResponse:
    """Intercept an MCP request and apply policy decisions.

    - Non-`tools/call` methods pass through untouched.
    - `tools/call`: the tool name comes from `params.name`; the serialized
      params become the policy payload. Allowed calls answer with
      `result: {"policy_decision": "allow", "reasons": [...]}`; blocked
      calls answer with JSON-RPC error `-32603` and
      `data: {"reasons": [...]}`.
    - Malformed params are treated as a policy no-match (allow) with a log.
    """
    # 1. Non-tools/call methods pass through untouched
    if request.method != "tools/call":
        return JsonRpcResponse(
            jsonrpc="2.0",
            id=request.id,
            result={"passed_through": True},
        )

    # 2. Extract tool name from params.name
    tool_name = _extract_tool_name(request.params)

    # 3. Build payload from params
    payload = _build_payload(request.params)

    # 4. Evaluate policy
    policy_request = _make_tool_request(tenant, tool_name, payload)
    decision: PolicyDecision = policy.evaluate(policy_request)

    if decision.allow:
        return JsonRpcResponse(
            jsonrpc="2.0",
            id=request.id,
            result={
                "policy_decision": "allow",
                "reasons": decision.reasons,
            },
        )
    else:
        return JsonRpcResponse(
            jsonrpc="2.0",
            id=request.id,
            error=JsonRpcError(
                code=POLICY_BLOCKED_ERROR_CODE,
                message="tool call blocked by TraceVault policy",
                data={"reasons": decision.reasons},
            ),
        )