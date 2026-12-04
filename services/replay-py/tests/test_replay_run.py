"""Replay HTTP tests (Step 5)."""

from fastapi.testclient import TestClient
from httpx import AsyncClient, ASGITransport

from app.main import app


def test_replay_run_happy_path(client: TestClient) -> None:
    """POST /replay/run happy path: 200 with replayed Trajectory, updated versions, trace_id.

    Scenario: replay a clean_run golden with candidate prompt/policy versions.
    """
    # First, create a replay request that matches the clean_run golden
    # clean_run has id "clean-run-001", seed 42, model gpt-4o-mini
    payload = {
        "trajectory_id": "clean-run-001",
        "candidate_prompt_version": "v1.1.0",
        "candidate_policy_version": "v2.0.0",
        "seed": 42,
    }

    response = client.post("/replay/run", json=payload)

    assert response.status_code == 200, f"Expected 200, got {response.status_code}: {response.text}"
    data = response.json()

    # Should be a Trajectory object
    from app.models.trajectory import Trajectory as TrajModel
    assert isinstance(data, dict)
    # Verify updated versions in metadata
    assert data["metadata"]["candidate_prompt_version"] == "v1.1.0", (
        f"Expected candidate_prompt_version v1.1.0, got {data['metadata'].get('candidate_prompt_version')}"
    )
    assert data["metadata"]["candidate_policy_version"] == "v2.0.0", (
        f"Expected candidate_policy_version v2.0.0, got {data['metadata'].get('candidate_policy_version')}"
    )
    # Should have a trace_id in metadata
    assert "trace_id" in data["metadata"], "Expected trace_id in metadata"
    # total_cost_microcents should be populated
    assert data["metadata"]["total_cost_microcents"] > 0, "Expected positive total_cost_microcents"
    # budget_remaining_microcents should be present
    assert "budget_remaining_microcents" in data["metadata"], "Expected budget_remaining_microcents in metadata"


# Async variant


def test_replay_run_unknown_golden_404(client: TestClient) -> None:
    """POST /replay/run with unknown trajectory_id returns 404 envelope."""
    payload = {
        "trajectory_id": "non-existent-id",
        "candidate_prompt_version": "v1.1.0",
        "candidate_policy_version": "v2.0.0",
    }

    response = client.post("/replay/run", json=payload)

    assert response.status_code == 404, f"Expected 404, got {response.status_code}: {response.text}"
    data = response.json()
    # FastAPI HTTPException wraps detail in {"detail": ...}
    assert "detail" in data, f"Expected 'detail' key in 404 response, got: {data}"
    detail = data["detail"]
    assert "error" in detail, f"Expected 'error' key in 404 detail, got: {detail}"
    assert detail["error"] == "unknown_trajectory_id", (
        f"Expected unknown_trajectory_id error, got: {detail.get('error')}"
    )


def test_replay_run_malformed_payload_422(client: TestClient) -> None:
    """POST /replay/run with malformed payload returns 422 validation error."""
    # Missing required fields
    payload = {
        "trajectory_id": "clean-run-001",
        # missing candidate_prompt_version and candidate_policy_version
    }

    response = client.post("/replay/run", json=payload)

    assert response.status_code == 422, f"Expected 422, got {response.status_code}: {response.text}"