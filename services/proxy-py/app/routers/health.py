"""`GET /health` liveness plus the current mode, build step, and trace store backend.

Mirrors the Rust `health` handler from services/proxy-rs/src/lib.rs.
"""

from __future__ import annotations

from fastapi import APIRouter, Header

from app.config import settings
from app.services.trace_store import InMemoryTraceStore, get_trace_store

router = APIRouter()


def _get_tenant(header_value: str | None) -> str:
    """Extract tenant from x-tracevault-tenant header, default to 'local'."""
    return header_value if header_value else settings.default_tenant


@router.get("/health")
async def health(x_tracevault_tenant: str | None = Header(None)) -> dict:
    """Liveness probe returning service status and configuration.

    - ``mock_upstream``: whether the deterministic mock upstream is active.
    - ``step``: the current proxy build step identifier.
    - ``trace_store``: the active trace store backend name.
    """
    tenant = _get_tenant(x_tracevault_tenant)
    trace_store = get_trace_store()

    # Report the trace store backend type
    if isinstance(trace_store, InMemoryTraceStore):
        backend = "in_memory"
    else:
        backend = trace_store.__class__.__name__

    return {
        "status": "ok",
        "service": "trace-vault-proxy",
        "mock_upstream": settings.mock_upstream,
        "step": settings.proxy_step,
        "trace_store": backend,
        "version": settings.service_version,
    }