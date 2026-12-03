"""`POST /v1/mcp/intercept` — parses a JSON-RPC 2.0 envelope and applies
tool-call policy via the mcp_intercept service.

Mirrors the Rust `mcp_intercept` handler from services/proxy-rs/src/lib.rs.
"""

from __future__ import annotations

import json
import uuid

from fastapi import APIRouter, Header, Request
from fastapi.responses import JSONResponse

from app.config import settings
from app.services.mcp_intercept import intercept, JsonRpcRequest, JsonRpcResponse, JsonRpcError
from app.services.policy_engine import PolicyEngine, scanner
from app.services.trace_store import InMemoryTraceStore, get_trace_store, TraceRecord, TraceVaultMeta
from app.routers.health import _get_tenant

router = APIRouter()
policy_engine = PolicyEngine.new(scanner)


async def _parse_json_rpc_request(request: Request) -> JsonRpcRequest:
    """Parse a JSON-RPC 2.0 request from the HTTP body."""
    body = await request.json()
    return JsonRpcRequest(
        jsonrpc=body.get("jsonrpc", "2.0"),
        method=body.get("method", ""),
        id=body.get("id"),
        params=body.get("params"),
    )


@router.post("/v1/mcp/intercept")
async def mcp_intercept(request: Request, x_tracevault_tenant: str = Header(None)) -> dict:
    """MCP JSON-RPC 2.0 interception with policy evaluation.

    - Non-`tools/call` methods pass through untouched.
    - `tools/call`: policy evaluation; allowed calls return result with
      policy_decision + reasons; blocked calls return JSON-RPC error
      -32603 with data.reasons + trace_id.
    - Malformed params are treated as a policy no-match (allow) with a log.
    """
    tenant = _get_tenant(x_tracevault_tenant)

    json_rpc_request = await _parse_json_rpc_request(request)

    # Intercept the tool call
    result = intercept(json_rpc_request, policy_engine, tenant)

    # Handle JsonRpcResponse return type from intercept function
    if isinstance(result, JsonRpcResponse):
        # Blocked by policy
        if result.error is not None:
            trace_store = get_trace_store()
            trace = TraceRecord(
                id=uuid.uuid4().hex,
                created_at="2026-01-01T00:00:00Z",  # simplified
                tenant=tenant,
                kind="mcp.intercept",
                summary="mcp tool call blocked by policy",
                tracevault_meta=TraceVaultMeta(
                    tenant=tenant,
                    model="",
                    secret_matches_redacted=0,
                    prompt_tokens=0,
                    completion_tokens=0,
                    total_cost_microcents=0,
                    trace_id="",
                ),
            )
            get_trace_store().record(trace)

            # Build JSON-RPC error with trace_id in data
            error_data = {"reasons": result.error.data.get("reasons", []), "trace_id": trace.id}
            error = JsonRpcError(
                code=-32603,
                message="tool call blocked by TraceVault policy",
                data=error_data,
            )
            response = JsonRpcResponse(jsonrpc="2.0", id=json_rpc_request.id, error=error)
            return JSONResponse(
                content={"jsonrpc": "2.0", "id": json_rpc_request.id, "error": {"code": error.code, "message": error.message, "data": error.data}},
                status_code=200,
            )
        # Allowed tool call
        else:
            trace_store = get_trace_store()
            trace = TraceRecord(
                id=uuid.uuid4().hex,
                created_at="2026-01-01T00:00:00Z",
                tenant=tenant,
                kind="mcp.intercept",
                summary=f"mcp intercept: {json_rpc_request.method} passed policy",
                tracevault_meta=TraceVaultMeta(
                    tenant=tenant,
                    model="",
                    secret_matches_redacted=0,
                    prompt_tokens=0,
                    completion_tokens=0,
                    total_cost_microcents=0,
                    trace_id="",
                ),
            )
            get_trace_store().record(trace)

            result_dict = result.result or {}
            result_dict["trace_id"] = trace.id
            return {"jsonrpc": "2.0", "id": json_rpc_request.id, "result": result_dict}

    # Fallback: result is a dict (legacy path)
    if result.get("error") is not None:
        # Blocked by policy - include trace_id in error data
        trace_store = get_trace_store()
        trace = TraceRecord(
            id=uuid.uuid4().hex,
            created_at="2026-01-01T00:00:00Z",  # simplified
            tenant=tenant,
            kind="mcp.intercept",
            summary="mcp tool call blocked by policy",
            tracevault_meta=TraceVaultMeta(
                tenant=tenant,
                model="",
                secret_matches_redacted=0,
                prompt_tokens=0,
                completion_tokens=0,
                total_cost_microcents=0,
                trace_id="",
            ),
        )
        get_trace_store().record(trace)

        # Build JSON-RPC error with trace_id in data
        error_data = {"reasons": result.get("error", {}).get("reasons", []), "trace_id": trace.id}
        error = JsonRpcError(
            code=-32603,
            message="tool call blocked by TraceVault policy",
            data=error_data,
        )
        response = JsonRpcResponse(jsonrpc="2.0", id=json_rpc_request.id, error=error)
        return JSONResponse(
            content={"jsonrpc": "2.0", "id": json_rpc_request.id, "error": {"code": error.code, "message": error.message, "data": error.data}},
            status_code=200,
        )

    # Allowed tool call - include trace_id in result
    trace_store = get_trace_store()
    trace = TraceRecord(
        id=uuid.uuid4().hex,
        created_at="2026-01-01T00:00:00Z",
        tenant=tenant,
        kind="mcp.intercept",
        summary=f"mcp intercept: {json_rpc_request.method} passed policy",
        tracevault_meta=TraceVaultMeta(
            tenant=tenant,
            model="",
            secret_matches_redacted=0,
            prompt_tokens=0,
            completion_tokens=0,
            total_cost_microcents=0,
            trace_id="",
        ),
    )
    get_trace_store().record(trace)

    result_dict = result.get("result", {})
    result_dict["trace_id"] = trace.id
    return {"jsonrpc": "2.0", "id": json_rpc_request.id, "result": result_dict}