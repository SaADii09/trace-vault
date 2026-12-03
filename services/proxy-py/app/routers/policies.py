"""`GET /v1/policies` — policy engine introspection (what is wired today),
plus the active trace store backend.

Mirrors the Rust `list_policies` handler from services/proxy-rs/src/lib.rs.
"""

from __future__ import annotations

from fastapi import APIRouter, Header

from app.config import settings
from app.routers.health import _get_tenant
from app.services.policy_engine import PolicyEngine, scanner
from app.services.redact import SecretScanner
from app.services.trace_store import InMemoryTraceStore, get_trace_store

router = APIRouter()
policy_engine = PolicyEngine.new(scanner)
redact_scanner = SecretScanner()


@router.get("/v1/policies")
async def policies(x_tracevault_tenant: str | None = Header(None)) -> dict:
    """Policy engine introspection reporting what rules are wired today.

    Returns sections:
    - ``step``: the proxy build step identifier.
    - ``patterns``: number of compiled redaction patterns.
    - ``entropy_enabled``: whether entropy gating is active.
    - ``trace_store``: trace store backend information.
    - ``denylist``: shell and SQL denylist rule counts.
    - ``budget``: budget tracking configuration.
    """
    tenant = _get_tenant(x_tracevault_tenant)

    # Policy introspection - build the description dict directly
    described = {
        "step": settings.proxy_step,
        "tenant": tenant,
        "patterns": redact_scanner.pattern_count(),
        "entropy_enabled": redact_scanner.entropy_enabled(),
    }

    # Trace store info
    trace_store = get_trace_store()
    if isinstance(trace_store, InMemoryTraceStore):
        described["trace_store"] = {"backend": "in_memory", "url": None}
    else:
        described["trace_store"] = {"backend": trace_store.__class__.__name__, "url": None}

    # Denylist information
    described["denylist"] = {
        "shell_rules": len(policy_engine._denylist["shell"]),
        "sql_rules": len(policy_engine._denylist["sql"]),
        "tool_call_rules": len(policy_engine._denylist["tool_call"]),
    }

    # Budget information
    described["budget"] = {
        "default_limit_microcents": settings.default_token_budget_microcents,
        "default_tenant": settings.default_tenant,
    }

    # Add step and tenant
    described["step"] = settings.proxy_step
    described["tenant"] = tenant

    return described