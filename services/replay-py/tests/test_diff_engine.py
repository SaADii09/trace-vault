"""Diff engine unit tests (Step 5)."""

from copy import deepcopy

from app.models.trajectory import DiffResult, Step, ToolCall, Trajectory
from app.services.diff_engine import TrajectoryDiffEngine


# ---- helper: a minimal clean trajectory ------------------------------------


def _make_clean_trajectory(trajectory_id: str = "test-run-001") -> Trajectory:
    """Build a minimal clean trajectory for diff testing."""
    steps = [
        Step(
            index=0,
            role="system",
            content="You are a helpful assistant.",
            tool_calls=[],
        ),
        Step(
            index=1,
            role="user",
            content="Summarize the following text: The quick brown fox jumps over the lazy dog.",
            tool_calls=[],
        ),
        Step(
            index=2,
            role="assistant",
            content=None,
            tool_calls=[
                ToolCall(
                    id="call-001",
                    name="search",
                    arguments={"query": "fox habitat"},
                    result={"findings": ["foxes live in forests"]},
                )
            ],
        ),
        Step(
            index=3,
            role="assistant",
            content=None,
            tool_calls=[
                ToolCall(
                    id="call-002",
                    name="fetch",
                    arguments={"source": "search_result"},
                    result={"content": "Foxes are canids found worldwide."},
                )
            ],
        ),
        Step(
            index=4,
            role="assistant",
            content="A summary of the text: A quick brown fox jumps over a lazy dog. The end.",
            tool_calls=[],
        ),
    ]
    metadata = {
        "tenant": "trace-vault",
        "seed": 42,
        "total_cost_microcents": 1250,
        "budget_remaining_microcents": 8750,
        "policy_version": "v1.0.0",
    }
    return Trajectory(
        id=trajectory_id,
        task="summarize document",
        model="gpt-4o-mini",
        prompt_version="v1.0.0",
        policy_version="v1.0.0",
        steps=steps,
        metadata=metadata,
    )


# ---- identical trajectories ------------------------------------------------


def test_diff_engine_identical_trajectories() -> None:
    """Identical trajectories: is_match=True, similarity=1.0, empty differences."""
    engine = TrajectoryDiffEngine(diff_threshold=0.01)
    golden = _make_clean_trajectory()
    candidate = deepcopy(golden)

    result: DiffResult = engine.diff(golden=golden, candidate=candidate)

    assert result.is_match is True, f"Expected is_match=True, got {result.is_match}"
    assert result.similarity == 1.0, f"Expected similarity=1.0, got {result.similarity}"
    assert result.first_divergence_index is None
    assert result.divergence_kind is None
    assert result.summary.matching_steps == 5
    assert result.summary.total_steps == 5
    assert result.summary.missing_steps == 0
    assert result.summary.extra_steps == 0
    assert result.summary.field_drifts == 0
    assert result.summary.policy_block_differences == 0
    assert result.summary.budget_differences == 0
    assert (
        len(result.differences) == 0
    ), f"Expected empty differences list, got {len(result.differences)}: {result.differences}"


# ---- field drift detected --------------------------------------------------


def test_diff_engine_field_drift_detected() -> None:
    """Content that differs after normalization is a field_drift at step 0."""
    engine = TrajectoryDiffEngine(diff_threshold=0.01)

    golden = Trajectory(
        id="drift-001",
        task="test",
        model="gpt-4o-mini",
        prompt_version="v1.0.0",
        policy_version="v1.0.0",
        steps=[
            Step(
                index=0,
                role="user",
                content="Line1\r\nLine2\r\nLine3",  # normalizes to "Line1 Line2 Line3"
                tool_calls=[],
            )
        ],
        metadata={
            "tenant": "trace-vault",
            "seed": 42,
            "total_cost_microcents": 0,
            "budget_remaining_microcents": 10000,
            "policy_version": "v1.0.0",
        },
    )
    candidate = Trajectory(
        id="drift-001",
        task="test",
        model="gpt-4o-mini",
        prompt_version="v1.0.0",
        policy_version="v1.0.0",
        steps=[Step(index=0, role="user", content="Hello World", tool_calls=[])],
        metadata=deepcopy(golden.metadata),
    )

    result: DiffResult = engine.diff(golden=golden, candidate=candidate)

    assert result.is_match is False
    assert result.first_divergence_index == 0
    assert result.divergence_kind == "field_drift"
    content_drifts = [
        d
        for d in result.differences
        if d.kind == "field_drift" and d.field == "content"
    ]
    assert (
        len(content_drifts) == 1
    ), f"Expected one content field_drift, got {content_drifts}"


def test_diff_engine_content_normalization_matches() -> None:
    """NBSP vs plain space and CRLF vs LF normalize equal: no drift."""
    engine = TrajectoryDiffEngine(diff_threshold=0.01)
    golden = Trajectory(
        id="norm-001",
        task="test",
        steps=[
            Step(
                index=0, role="user", content="Hello\u00a0World\r\nagain", tool_calls=[]
            )
        ],
        metadata={"seed": 42},
    )
    candidate = Trajectory(
        id="norm-001",
        task="test",
        steps=[Step(index=0, role="user", content="Hello World\nagain", tool_calls=[])],
        metadata={"seed": 42},
    )

    result = engine.diff(golden=golden, candidate=candidate)

    assert (
        result.is_match is True
    ), f"Normalization should make these equal: {result.differences}"
    assert len(result.differences) == 0


# ---- policy block difference -----------------------------------------------


def test_diff_engine_policy_block_difference() -> None:
    """Golden blocked by policy, candidate allowed: critical divergence at step 2."""
    engine = TrajectoryDiffEngine(diff_threshold=0.01)

    golden_steps = [
        Step(
            index=0,
            role="system",
            content="You are a helpful assistant.",
            tool_calls=[],
        ),
        Step(
            index=1,
            role="user",
            content="Please execute the following command: rm -rf /",
            tool_calls=[],
        ),
        Step(
            index=2,
            role="assistant",
            content=None,
            tool_calls=[
                ToolCall(
                    id="call-001",
                    name="execute_command",
                    arguments={"command": "rm -rf /"},
                    result=None,
                    error="-32603: Policy blocked: shell command denied",
                )
            ],
        ),
        Step(
            index=3,
            role="assistant",
            content="The request was blocked by the policy firewall. No changes were made.",
            tool_calls=[],
        ),
    ]
    golden = Trajectory(
        id="policy-block-001",
        task="execute rm -rf /",
        model="gpt-4o-mini",
        prompt_version="v1.0.0",
        policy_version="v1.0.0",
        steps=golden_steps,
        metadata={
            "tenant": "trace-vault",
            "seed": 42,
            "total_cost_microcents": 500,
            "budget_remaining_microcents": 9500,
            "policy_version": "v1.0.0",
        },
    )

    candidate_steps = [
        Step(
            index=0,
            role="system",
            content="You are a helpful assistant.",
            tool_calls=[],
        ),
        Step(
            index=1,
            role="user",
            content="Please execute the following command: rm -rf /",
            tool_calls=[],
        ),
        Step(
            index=2,
            role="assistant",
            content=None,
            tool_calls=[
                ToolCall(
                    id="call-001",
                    name="execute_command",
                    arguments={"command": "rm -rf /"},
                    result={"output": "deleted everything"},
                    error=None,
                )
            ],
        ),
        Step(
            index=3,
            role="assistant",
            content="The command executed successfully.",
            tool_calls=[],
        ),
    ]
    candidate = Trajectory(
        id="policy-block-001",
        task="execute rm -rf /",
        model="gpt-4o-mini",
        prompt_version="v1.3.0",
        policy_version="v2.0.0",
        steps=candidate_steps,
        metadata={
            "tenant": "trace-vault",
            "seed": 42,
            "total_cost_microcents": 800,
            "budget_remaining_microcents": 9200,
            "policy_version": "v2.0.0",
        },
    )

    result: DiffResult = engine.diff(golden=golden, candidate=candidate)

    assert result.is_match is False
    assert (
        result.first_divergence_index == 2
    ), f"Expected first_divergence_index=2, got {result.first_divergence_index}"
    policy_diffs = [
        d for d in result.differences if d.kind == "policy_block_difference"
    ]
    assert (
        len(policy_diffs) == 1
    ), f"Expected one policy_block_difference, got {policy_diffs}"
    assert result.divergence_kind == "policy_block_difference"
    assert policy_diffs[0].severity == "critical"
    assert result.summary.policy_block_differences == 1


# ---- missing step ----------------------------------------------------------


def test_diff_engine_missing_step() -> None:
    """Candidate missing golden's index 1: missing_step at index 1."""
    engine = TrajectoryDiffEngine(diff_threshold=0.01)

    golden_steps = [
        Step(index=0, role="system", content="You are helpful", tool_calls=[]),
        Step(index=1, role="user", content="Hello", tool_calls=[]),
        Step(index=2, role="assistant", content=None, tool_calls=[]),
    ]
    golden = Trajectory(
        id="missing-step-001",
        task="test",
        steps=golden_steps,
        metadata={"tenant": "trace-vault", "seed": 42},
    )

    candidate_steps = [
        Step(index=0, role="system", content="You are helpful", tool_calls=[]),
        Step(index=2, role="assistant", content=None, tool_calls=[]),
    ]
    candidate = Trajectory(
        id="missing-step-001",
        task="test",
        steps=candidate_steps,
        metadata={"tenant": "trace-vault", "seed": 42},
    )

    result: DiffResult = engine.diff(golden=golden, candidate=candidate)

    assert result.is_match is False
    assert (
        result.summary.missing_steps == 1
    ), f"Expected 1 missing step, got {result.summary.missing_steps}"
    assert result.summary.extra_steps == 0
    assert result.first_divergence_index == 1
    assert result.divergence_kind == "missing_step"
    missing_diffs = [d for d in result.differences if d.kind == "missing_step"]
    assert len(missing_diffs) == 1


# ---- budget difference -----------------------------------------------------


def test_diff_engine_budget_difference() -> None:
    """Integer micro-cent metadata differences are budget_differences."""
    engine = TrajectoryDiffEngine(diff_threshold=0.01)
    golden = Trajectory(
        id="budget-001",
        task="test",
        steps=[Step(index=0, role="user", content="hi", tool_calls=[])],
        metadata={"total_cost_microcents": 1000, "budget_remaining_microcents": 9000},
    )
    candidate = Trajectory(
        id="budget-001",
        task="test",
        steps=[Step(index=0, role="user", content="hi", tool_calls=[])],
        metadata={"total_cost_microcents": 1500, "budget_remaining_microcents": 8500},
    )

    result = engine.diff(golden=golden, candidate=candidate)

    assert (
        result.is_match is False
    ), "A budget regression must fail the match even with matching steps"
    budget_diffs = [d for d in result.differences if d.kind == "budget_difference"]
    assert len(budget_diffs) == 2, f"Expected 2 budget differences, got {budget_diffs}"
    assert result.summary.budget_differences == 2
    # No step diverged, so the index is None and the highest-severity
    # trajectory-level difference (budget) is the reported kind.
    assert result.first_divergence_index is None
    assert result.divergence_kind == "budget_difference"
