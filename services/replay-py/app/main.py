"""FastAPI application entrypoint for the TraceVault replay service.

Run locally with: ``uvicorn app.main:app --host 0.0.0.0 --port 8000``
(all values configurable via ``REPLAY_*`` environment variables).
"""

import logging
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager

from fastapi import FastAPI

from app.config import settings
from app.routers import health, replay_diff, replay_run

logger = logging.getLogger("trace_vault.replay")

if not logging.getLogger().handlers:  # pragma: no cover - depends on host env
    logging.basicConfig(
        level=settings.log_level.upper(),
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
    )


@asynccontextmanager
async def lifespan(_: FastAPI) -> AsyncIterator[None]:
    """Log service startup/shutdown with the active configuration."""
    logger.info(
        "TraceVault replay service starting up: host=%s port=%s log_level=%s "
        "golden_trajectories_dir=%s diff_threshold=%s",
        settings.host,
        settings.port,
        settings.log_level,
        settings.golden_trajectories_dir,
        settings.diff_threshold,
    )
    yield
    logger.info("TraceVault replay service shutting down")


app = FastAPI(
    title="TraceVault Replay Service",
    version="0.1.0",
    lifespan=lifespan,
)

app.include_router(health.router)
app.include_router(replay_run.router)
app.include_router(replay_diff.router)
