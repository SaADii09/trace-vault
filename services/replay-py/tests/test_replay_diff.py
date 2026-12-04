"""Replay diff HTTP tests (Step 5)."""

from fastapi.testclient import TestClient
import json

from app.models.trajectory import ToolCall


def _load_golden_fixture(name: str) -> dict:
    """Load a golden trajectory fixture JSON by name.

    Supported names: clean_run, policy_blocked_tool, budget_exceeded, multi_step_tool_chain
    """
    from pathlib import Path

    golden_dir = Path(__file__).resolve().parent.parent / "golden" / "trajectories"
    path = golden_dir / f"{name}.json"
    text = path.read_text(encoding="utf-8")
    return json.loads(text)


def test_replay_diff_happy_path(client: TestClient) -> None:
    """POST /replay/diff happy path: 200 with DiffResult.

    Scenario: diff a clean_run golden against a slightly modified candidate.
    """
    golden_data = _load_golden_fixture("clean_run")
    from app.models.trajectory import Trajectory

    golden = Trajectory.model_validate(golden_data)
    from copy import deepcopy

    candidate = deepcopy(golden)

    # Modify candidate's first step content to create a field drift
    if candidate.steps:
        candidate.steps[0].content = "Modified content"

    payload = {
        "golden": golden.model_dump(),
        "candidate": candidate.model_dump(),
    }

    response = client.post("/replay/diff", json=payload)

    assert (
        response.status_code == 200
    ), f"Expected 200, got {response.status_code}: {response.text}"
    data = response.json()

    # Should be a DiffResult object
    assert "is_match" in data
    assert "similarity" in data
    assert "differences" in data
    assert "trajectory_id" in data
    assert "first_divergence_index" in data
    assert "divergence_kind" in data
    assert "summary" in data

    # Should detect the content drift
    assert data["is_match"] is False, "Expected is_match=False when content differs"
    assert len(data["differences"]) > 0, "Expected at least one difference detail"


def test_replay_diff_extra_step_graceful(client: TestClient) -> None:
    """POST /replay/diff with candidate that has more steps than golden → extra_step graceful.

    Scenario: golden has 1 step (system prompt), candidate has 5 steps (full trajectory).
    The diff should gracefully detect extra steps in the candidate.
    """
    from copy import deepcopy
    from app.models.trajectory import Trajectory, Step

    # Use a minimal golden with just 1 step
    golden_data = {
        "id": "minimal-golden",
        "task": "test",
        "model": "gpt-4o-mini",
        "prompt_version": "v1.0.0",
        "policy_version": "v1.0.0",
        "steps": [
            {
                "index": 0,
                "role": "system",
                "content": "You are a helpful assistant.",
                "tool_calls": [],
            }
        ],
        "metadata": {
            "tenant": "trace-vault",
            "seed": 42,
            "total_cost_microcents": 0,
            "budget_remaining_microcents": 10000,
            "policy_version": "v1.0.0",
        },
    }
    golden = Trajectory.model_validate(golden_data)

    # Candidate has 5 steps (extra steps beyond the golden's single system step)
    candidate_steps = [
        Step(
            index=0,
            role="system",
            content="You are a helpful assistant.",
            tool_calls=[],
        ),
        Step(index=1, role="user", content="Hello, world!", tool_calls=[]),
        Step(
            index=2,
            role="assistant",
            content=None,
            tool_calls=[
                ToolCall(
                    id="call-001",
                    name="search",
                    arguments={"query": "test"},
                    result={"findings": ["test result"]},
                )
            ],
        ),
        Step(index=3, role="assistant", content="Test summary", tool_calls=[]),
        Step(index=4, role="assistant", content="Final note", tool_calls=[]),
    ]
    candidate = deepcopy(golden)
    candidate.steps = candidate_steps

    payload = {
        "golden": golden.model_dump(),
        "candidate": candidate.model_dump(),
    }

    response = client.post("/replay/diff", json=payload)

    assert (
        response.status_code == 200
    ), f"Expected 200, got {response.status_code}: {response.text}"
    data = response.json()

    # Should detect extra steps in candidate
    assert (
        data["summary"]["extra_steps"] > 0
    ), f"Expected extra_steps > 0, got {data['summary']['extra_steps']}"
    # is_match should be False due to step count difference
    assert data["is_match"] is False, "Expected is_match=False when step counts differ"
    # Should have extra_step in divergence kind
    assert (
        data["divergence_kind"] == "extra_step"
    ), f"Expected divergence_kind=extra_step, got {data['divergence_kind']}"


def test_replay_diff_malformed_payload_422(client: TestClient) -> None:
    """POST /replay/diff with malformed payload returns 422 validation error."""
    # Missing required fields
    payload = {
        "golden": {},
        "candidate": {},
    }

    response = client.post("/replay/diff", json=payload)

    assert (
        response.status_code == 422
    ), f"Expected 422, got {response.status_code}: {response.text}"
