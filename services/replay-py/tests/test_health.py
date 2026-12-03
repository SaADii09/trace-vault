"""Tests for GET /health."""

from fastapi.testclient import TestClient
from httpx import AsyncClient


def test_health_returns_ok(client: TestClient) -> None:
    """GET /health returns 200 with the exact ok payload."""
    response = client.get("/health")
    assert response.status_code == 200
    assert response.json() == {"status": "ok"}


async def test_health_returns_ok_async(async_client: AsyncClient) -> None:
    """GET /health also works through the async httpx client."""
    response = await async_client.get("/health")
    assert response.status_code == 200
    assert response.json() == {"status": "ok"}
