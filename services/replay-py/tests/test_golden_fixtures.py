"""TDD: Golden trajectory fixture validation.

Each golden JSON file must parse as a valid Trajectory model, have
contiguous step indexes starting from 0, and contain well-formed
tool_calls with id/name/arguments/result.  Metadata must include
tenant, seed, total_cost_microcents, budget_remaining_microcents,
policy_version fields.
"""

import json
from pathlib import Path

import pytest

from app.models.trajectory import Trajectory


GOLDEN_DIR = Path(__file__).resolve().parent.parent / "golden" / "trajectories"


def _load_golden(name: str) -> Trajectory:
    """Load a single golden fixture and validate it against the Trajectory model."""
    path = GOLDEN_DIR / f"{name}.json"
    text = path.read_text(encoding="utf-8")
    data = json.loads(text)
    trajectory = Trajectory.model_validate(data)
    return trajectory


# --- fixture existence test: all 4 must exist -------------------------------


@pytest.mark.parametrize(
    "name",
    ["clean_run", "policy_blocked_tool", "budget_exceeded", "multi_step_tool_chain"],
)
def test_golden_fixtures_exist(name: str) -> None:
    """All 4 golden trajectory fixtures must exist on disk."""
    path = GOLDEN_DIR / f"{name}.json"
    assert path.is_file(), f"Missing golden fixture: {path}"


# --- model-parsing test: each fixture must validate against Trajectory ----------


@pytest.mark.parametrize(
    "name",
    ["clean_run", "policy_blocked_tool", "budget_exceeded", "multi_step_tool_chain"],
)
def test_golden_fixtures_parse_as_trajectory(name: str) -> None:
    """Each golden fixture must parse as a valid Trajectory model."""
    trajectory = _load_golden(name)
    assert isinstance(trajectory, Trajectory)


# --- contiguous step indexes test -------------------------------------------


@pytest.mark.parametrize(
    "name",
    ["clean_run", "policy_blocked_tool", "budget_exceeded", "multi_step_tool_chain"],
)
def test_golden_fixtures_have_contiguous_step_indexes(name: str) -> None:
    """Step indexes must be contiguous starting from 0."""
    trajectory = _load_golden(name)
    indexes = [step.index for step in trajectory.steps]
    expected = list(range(len(indexes)))
    assert indexes == expected, (
        f"Golden '{name}': step indexes {indexes} are not contiguous starting from 0, "
        f"expected {expected}"
    )


# --- tool_calls structure test ----------------------------------------------


@pytest.mark.parametrize(
    "name",
    ["clean_run", "policy_blocked_tool", "budget_exceeded", "multi_step_tool_chain"],
)
def test_golden_fixtures_tool_calls_have_required_fields(name: str) -> None:
    """Each tool_call must have id, name, arguments, result."""
    trajectory = _load_golden(name)
    for step in trajectory.steps:
        for tool_call in trajectory.steps[0].tool_calls if trajectory.steps else []:
            # Check all steps' tool calls
            pass
    # Validate all tool calls across all steps
    for step in trajectory.steps:
        for tool_call in step.tool_calls:
            assert hasattr(
                tool_call, "id"
            ), f"Missing 'id' in tool_call step {step.index}"
            assert hasattr(
                tool_call, "name"
            ), f"Missing 'name' in tool_call step {step.index}"
            assert hasattr(
                tool_call, "arguments"
            ), f"Missing 'arguments' in tool_call step {step.index}"
            assert hasattr(
                tool_call, "result"
            ), f"Missing 'result' in tool_call step {step.index}"


# --- metadata fields test ---------------------------------------------------


@pytest.mark.parametrize(
    "name",
    ["clean_run", "policy_blocked_tool", "budget_exceeded", "multi_step_tool_chain"],
)
def test_golden_fixtures_have_required_metadata(name: str) -> None:
    """Metadata must contain tenant, seed, total_cost_microcents, budget_remaining_microcents, policy_version."""
    trajectory = _load_golden(name)
    metadata = trajectory.metadata
    required_keys = {
        "tenant",
        "seed",
        "total_cost_microcents",
        "budget_remaining_microcents",
        "policy_version",
    }
    missing = required_keys - set(metadata.keys())
    assert (
        not missing
    ), f"Golden '{name}': missing metadata keys {missing}, found {set(metadata.keys())}"


# --- tool_calls id/name/arguments/result type test ---------------------------


@pytest.mark.parametrize(
    "name",
    ["clean_run", "policy_blocked_tool", "budget_exceeded", "multi_step_tool_chain"],
)
def test_golden_fixtures_tool_call_fields_types(name: str) -> None:
    """tool_call id must be str, name must be str, arguments must be dict, result must be any."""
    trajectory = _load_golden(name)
    for step in trajectory.steps:
        for tool_call in step.tool_calls:
            assert isinstance(
                tool_call.id, str
            ), f"tool_call.id must be str, got {type(tool_call.id)}"
            assert isinstance(
                tool_call.name, str
            ), f"tool_call.name must be str, got {type(tool_call.name)}"
            assert isinstance(
                tool_call.arguments, dict
            ), f"tool_call.arguments must be dict, got {type(tool_call.arguments)}"
            # result can be any type including None


# --- replay round-trip: determinism + structure preservation ----------------


def test_replay_against_golden_clean_run_matches() -> None:
    """Replaying the same golden twice diffs to is_match=True (determinism), and
    the replay preserves the golden's structure.

    Note on the contract: a replay replaces recorded tool results with the
    deterministic mock's responses, so a replay is NOT expected to equal the
    golden byte-for-byte — recorded real-world results cannot be reproduced
    offline. What must hold is that replay is deterministic (two replays of
    the same golden are identical under the diff engine) and structure
    preserving (step count, roles, tool-call names, candidate versions,
    trace id).
    """
    from app.services.diff_engine import TrajectoryDiffEngine
    from app.services.replay_engine import DeterministicReplayEngine

    golden = _load_golden("clean_run")
    engine = DeterministicReplayEngine()
    first = engine.run(golden)
    second = engine.run(golden)

    determinism = TrajectoryDiffEngine(diff_threshold=0.01).diff(
        golden=first, candidate=second
    )
    assert (
        determinism.is_match is True
    ), f"Two replays of the same golden must be identical: {determinism.differences}"
    assert determinism.similarity == 1.0

    assert len(first.steps) == len(golden.steps), "replay must preserve the step count"
    for golden_step, replayed_step in zip(golden.steps, first.steps):
        assert golden_step.role == replayed_step.role
        assert [c.name for c in golden_step.tool_calls] == [
            c.name for c in replayed_step.tool_calls
        ]
    assert first.metadata.get("trace_id"), "replay must record a trace id"
