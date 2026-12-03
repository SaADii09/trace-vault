"""FastAPI application entrypoint for the TraceVault Python policy proxy.

Run locally with::

    uvicorn app.main:app --host 0.0.0.0 --port 8080

(all values configurable via ``PROXY_*`` / ``CHRONOS_MOCK_UPSTREAM``).

This service is an **exact behavioural port** of the Rust axum proxy
(``services/proxy-rs``): the same five routes, the same JSON shapes, the
same deterministic mock upstream, redaction scanner, denylists, budget
accounting and trace store. See ``README.md`` for the parity contract and
``docs/superpowers/plans/2026-12-04-step4-trace-vault.md`` §2 for the plan.

C9 adds the five routers to :data:`app`.
"""

from __future__ import annotations

import logging
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager

from fastapi import FastAPI

from app.config import settings
from app.middleware import TraceMiddleware

logger = logging.getLogger("trace_vault.proxy")

if not logging.getLogger().handlers:  # pragma: no cover - depends on host env
    logging.basicConfig(
        level=settings.log_level.upper(),
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
    )


@asynccontextmanager
async def lifespan(_: FastAPI) -> AsyncIterator[None]:
    """Log service startup/shutdown with the active configuration."""
    logger.info(
        "TraceVault python proxy starting up: host=%s port=%s mock_upstream=%s "
        "log_level=%s default_token_budget_microcents=%s",
        settings.host,
        settings.port,
        settings.mock_upstream,
        settings.log_level,
        settings.default_token_budget_microcents,
    )
    yield
    logger.info("TraceVault python proxy shutting down")


def create_app() -> FastAPI:
    """Build the FastAPI application (routers are wired in during Step 4 C9)."""
    application = FastAPI(
        title="TraceVault Proxy (Python)",
        version=settings.service_version,
        lifespan=lifespan,
    )
    application.add_middleware(TraceMiddleware)
    # C9: include the five routers
    from app.routers import health, chat, mcp, traces, policies  # noqa: F401
    application.include_router(health.router)
    application.include_router(chat.router)
    application.include_router(mcp.router)
    application.include_router(traces.router)
    application.include_router(policies.router)
    return application


app = create_app()