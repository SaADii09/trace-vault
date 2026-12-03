"""`GET /v1/traces` — newest-first trace listing with tenant filter and
composite pagination cursor.

Mirrors the Rust `list_traces` handler from services/proxy-rs/src/lib.rs.
"""

from __future__ import annotations

from fastapi import APIRouter, Header, Request, Query

from app.config import settings
from datetime import datetime
from app.services.trace_store import InMemoryTraceStore, get_trace_store, TraceQuery, TraceRecord, decode_cursor, TraceVaultMeta
from app.routers.health import _get_tenant

router = APIRouter()


@router.get("/v1/traces")
async def list_traces(
    x_tracevault_tenant: str | None = Header(None),
    limit: int = Query(50, ge=1, le=200),
    cursor: str | None = Query(None),
) -> dict:
    """Trace listing with tenant filter and cursor pagination.

    Parameters:
    - ``limit``: Page size (1-200, default 50).
    - ``cursor``: Opaque base64 pagination cursor (created_at_ms|id).
    - ``x-tracevault-tenant``: Tenant identifier (default "local").
    """
    tenant = _get_tenant(x_tracevault_tenant)

    # Build the query
    query = TraceQuery(limit=limit, tenant=tenant)

    # Apply cursor if provided
    if cursor is not None:
        decoded = decode_cursor(cursor)
        if decoded is not None:
            query.cursor = cursor
            query.cursor_created_at_ms = decoded.get("created_at_ms")

    # Query the trace store
    trace_store = get_trace_store()
    records = trace_store.query(query)

    # Build next_cursor if the page was full
    next_cursor = None
    if len(records) == limit:
        last = records[-1]
        # created_at is ISO-8601 string, parse it to get milliseconds
        dt = datetime.fromisoformat(last.created_at.replace("Z", "+00:00"))
        last_ms = int(dt.timestamp() * 1000) if last.created_at else 0
        cursor_b64 = f"{last_ms}|{last.id}"
        next_cursor = cursor_b64

    # Format records for response
    formatted_records = []
    for rec in records:
        formatted_records.append({
            "id": rec.id,
            "created_at": rec.created_at,
            "tenant": rec.tenant,
            "kind": rec.kind,
            "summary": rec.summary,
            "tracevault_meta": {
                "tenant": rec.tracevault_meta.tenant if rec.tracevault_meta else "",
                "model": rec.tracevault_meta.model if rec.tracevault_meta else "",
                "secret_matches_redacted": rec.tracevault_meta.secret_matches_redacted if rec.tracevault_meta else 0,
                "prompt_tokens": rec.tracevault_meta.prompt_tokens if rec.tracevault_meta else 0,
                "completion_tokens": rec.tracevault_meta.completion_tokens if rec.tracevault_meta else 0,
                "total_cost_microcents": rec.tracevault_meta.total_cost_microcents if rec.tracevault_meta else 0,
                "trace_id": rec.tracevault_meta.trace_id if rec.tracevault_meta else "",
            },
        })

    return {
        "count": len(records),
        "next_cursor": next_cursor,
        "traces": formatted_records,
    }