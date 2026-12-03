"""Shared pytest fixtures: a sync TestClient and an async httpx client."""

import pytest
from fastapi.testclient import TestClient
from httpx import ASGITransport, AsyncClient

from app.main import app


@pytest.fixture()
def client() -> TestClient:
    """Synchronous test client; entering the context runs the app lifespan."""
    with TestClient(app) as test_client:
        yield test_client


@pytest.fixture()
async def async_client() -> AsyncClient:
    """Async httpx client bound to the ASGI app (lifespan not exercised)."""
    transport = ASGITransport(app=app)
    async with AsyncClient(transport=transport, base_url="http://testserver") as ac:
        yield ac
