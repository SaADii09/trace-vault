"""Real tests for C7: mcp_intercept — JSON-RPC 2.0 envelope interception.

Mirrors the Rust test suite in services/proxy-rs/src/mcp.rs.
"""

import pytest
import json

from app.services.mcp_intercept import (
    intercept,
    JsonRpcRequest,
    JsonRpcResponse,
    JsonRpcError,
    POLICY_BLOCKED_ERROR_CODE,
)
from app.services.policy_engine import PolicyEngine, scanner


def rpc_request(method: str, params: dict) -> JsonRpcRequest:
    """Build a JSON-RPC request."""
    return JsonRpcRequest(
        jsonrpc="2.0",
        method=method,
        id=7,
        params=params,
    )


def engine() -> PolicyEngine:
    """Build a PolicyEngine with production rules."""
    from app.services.policy_engine import PolicyEngine as PE
    return PE.new(scanner)


class TestInterceptPassthrough:
    def test_passthrough_non_tools_call(self):
        response = intercept(
            rpc_request("resources/list", {}),
            engine(),
            "local",
        )
        assert response.result == {"passed_through": True}
        assert response.error is None


class TestInterceptToolCallAllowed:
    def test_tool_call_allowed(self):
        response = intercept(
            rpc_request(
                "tools/call",
                {"name": "read_file", "arguments": {"path": "/tmp/data.txt"}},
            ),
            engine(),
            "local",
        )
        assert response.result == {"policy_decision": "allow", "reasons": []}
        assert response.error is None


class TestInterceptToolCallBlocked:
    def test_tool_call_blocked_shell(self):
        response = intercept(
            rpc_request(
                "tools/call",
                {"name": "run_shell_command", "arguments": {"command": "rm -rf /"}},
            ),
            engine(),
            "local",
        )
        error = response.error
        assert error is not None
        assert error.code == POLICY_BLOCKED_ERROR_CODE
        reasons = error.data.get("reasons")
        assert reasons is not None
        assert len(reasons) > 0
        assert any("shell" in r.lower() or "tool-shell-exec" in r for r in reasons)
        assert response.result is None

    def test_tool_call_blocked_sql(self):
        response = intercept(
            rpc_request(
                "tools/call",
                {"name": "query_database", "arguments": {"query": "DROP TABLE users"}},
            ),
            engine(),
            "local",
        )
        error = response.error
        assert error is not None
        assert error.code == POLICY_BLOCKED_ERROR_CODE
        reasons = error.data.get("reasons")
        assert reasons is not None
        assert len(reasons) > 0
        assert any("sql" in r.lower() or "tool-sql-exec" in r for r in reasons)
        assert response.result is None


class TestInterceptMissingToolName:
    def test_missing_tool_name_passthrough_like(self):
        """When params has no 'name' field, tool_name is None and the call
        should still be evaluated (not pass-through) since the method IS
        tools/call. This tests the handling of a missing tool name."""
        # If name is missing, tool_name will be None
        # The policy evaluate will see tool_name is None and skip tool-call checks
        # but still apply secret scan + shell/sql heuristics
        response = intercept(
            rpc_request(
                "tools/call",
                {},  # no name field
            ),
            engine(),
            "local",
        )
        # With no tool name and no suspicious payload, it should allow
        assert response.result is not None