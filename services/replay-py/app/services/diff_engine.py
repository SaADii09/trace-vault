"""Trajectory regression diff engine (Step 5).

Compares a golden trajectory against a candidate one, step by step:

* steps are aligned by their ``index`` field (the trajectory's own sequence
  position); indexes present in only one side are ``missing_step`` /
  ``extra_step`` differences,
* aligned steps compare role exactly, content after NBSP/CRLF/whitespace
  normalization, tool calls by ``id`` (falling back to name + arguments),
  arguments/results via canonical JSON (``sort_keys`` so key order and
  ``1`` vs ``1.0`` do not matter),
* policy-block differences compare the tool call's ``error`` shape (a blocked
  golden vs an allowed candidate, or vice versa),
* budget differences compare the integer micro-cent metadata exactly,
* ``first_divergence_index`` / ``divergence_kind`` report the first differing
  step and its highest-severity difference; ``similarity`` is the fraction of
  matching steps and ``is_match`` compares it against the diff threshold.

The engine is pure and synchronous: no I/O, no clock, no randomness — the
same inputs always produce the same ``DiffResult``.
"""

from __future__ import annotations

import json
import re
from typing import Any

from app.models.trajectory import (
    DiffDetail,
    DiffResult,
    DiffSummary,
    Step,
    ToolCall,
    Trajectory,
)

# Severity ordering: later = more severe. Used to pick the headline
# ``divergence_kind`` for a step and to order nothing else.
_SEVERITY_RANK = {"minor": 0, "major": 1, "critical": 2}

_BUDGET_FIELDS = ("total_cost_microcents", "budget_remaining_microcents")


class TrajectoryDiffEngine:
    """Compares a golden trajectory against a candidate one."""

    def __init__(self, diff_threshold: float = 0.01) -> None:
        """Store the similarity threshold used for the ``is_match`` verdict."""
        self.diff_threshold = diff_threshold

    # -- public API -----------------------------------------------------------

    def diff(self, golden: Trajectory, candidate: Trajectory) -> DiffResult:
        """Diff ``golden`` against ``candidate`` and return a ``DiffResult``."""
        differences: list[DiffDetail] = []

        golden_by_index = {step.index: step for step in golden.steps}
        candidate_by_index = {step.index: step for step in candidate.steps}

        for index in sorted(golden_by_index.keys() - candidate_by_index.keys()):
            differences.append(
                DiffDetail(
                    step_index=index,
                    kind="missing_step",
                    field=None,
                    golden_value=golden_by_index[index].model_dump(),
                    candidate_value=None,
                    severity="major",
                )
            )
        for index in sorted(candidate_by_index.keys() - golden_by_index.keys()):
            differences.append(
                DiffDetail(
                    step_index=index,
                    kind="extra_step",
                    field=None,
                    golden_value=None,
                    candidate_value=candidate_by_index[index].model_dump(),
                    severity="major",
                )
            )

        matching_steps = 0
        for index in sorted(golden_by_index.keys() & candidate_by_index.keys()):
            step_differences = self._diff_step(
                golden_by_index[index], candidate_by_index[index]
            )
            if not step_differences:
                matching_steps += 1
            differences.extend(step_differences)

        differences.extend(self._diff_budget(golden, candidate))

        details_sorted = sorted(differences, key=lambda d: d.step_index)
        # First divergence is a STEP-level property: budget differences are
        # trajectory-level and must not hijack the first diverging step index.
        step_details_sorted = [d for d in details_sorted if d.step_index >= 0]
        first_index: int | None = None
        first_kind: str | None = None
        if step_details_sorted:
            first_index = step_details_sorted[0].step_index
            at_first = [d for d in step_details_sorted if d.step_index == first_index]
            at_first.sort(key=lambda d: -_SEVERITY_RANK.get(d.severity, 0))
            first_kind = at_first[0].kind
        elif details_sorted:
            # No step-level difference diverged; surface the highest-severity
            # trajectory-level difference (e.g. budget drift) as the kind with
            # a None index — no step diverged.
            ranked = sorted(
                details_sorted, key=lambda d: -_SEVERITY_RANK.get(d.severity, 0)
            )
            first_kind = ranked[0].kind

        total = max(len(golden.steps), len(candidate.steps))
        similarity = (matching_steps / total) if total else 1.0
        similarity = max(0.0, min(1.0, similarity))
        # A match requires both step-level similarity and the absence of any
        # major/critical divergence (policy-block flips, budget drift, missing
        # or extra steps are regressions even when the step ratio looks fine).
        blocking = any(d.severity in ("major", "critical") for d in details_sorted)

        summary = DiffSummary(
            total_steps=total,
            matching_steps=matching_steps,
            missing_steps=sum(1 for d in details_sorted if d.kind == "missing_step"),
            extra_steps=sum(1 for d in details_sorted if d.kind == "extra_step"),
            field_drifts=sum(1 for d in details_sorted if d.kind == "field_drift"),
            policy_block_differences=sum(
                1 for d in details_sorted if d.kind == "policy_block_difference"
            ),
            budget_differences=sum(
                1 for d in details_sorted if d.kind == "budget_difference"
            ),
        )

        return DiffResult(
            trajectory_id=golden.id,
            is_match=(similarity >= (1.0 - self.diff_threshold)) and not blocking,
            similarity=similarity,
            first_divergence_index=first_index,
            divergence_kind=first_kind,
            summary=summary,
            differences=details_sorted,
        )

    # -- internals ------------------------------------------------------------

    def _diff_step(self, golden: Step, candidate: Step) -> list[DiffDetail]:
        details: list[DiffDetail] = []
        index = golden.index

        if golden.role != candidate.role:
            details.append(
                DiffDetail(
                    step_index=index,
                    kind="field_drift",
                    field="role",
                    golden_value=golden.role,
                    candidate_value=candidate.role,
                    severity="major",
                )
            )

        if self._normalize_text(golden.content) != self._normalize_text(
            candidate.content
        ):
            details.append(
                DiffDetail(
                    step_index=index,
                    kind="field_drift",
                    field="content",
                    golden_value=golden.content,
                    candidate_value=candidate.content,
                    severity="minor",
                )
            )

        details.extend(
            self._diff_tool_calls(golden.tool_calls, candidate.tool_calls, index)
        )
        return details

    def _diff_tool_calls(
        self, golden_calls: list[ToolCall], candidate_calls: list[ToolCall], index: int
    ) -> list[DiffDetail]:
        details: list[DiffDetail] = []
        golden_by_id = {call.id: call for call in golden_calls}
        candidate_by_id = {call.id: call for call in candidate_calls}

        for call_id in sorted(golden_by_id.keys() - candidate_by_id.keys()):
            details.append(
                DiffDetail(
                    step_index=index,
                    kind="missing_step",
                    field=f"tool_calls[{call_id}]",
                    golden_value=golden_by_id[call_id].model_dump(),
                    candidate_value=None,
                    severity="major",
                )
            )
        for call_id in sorted(candidate_by_id.keys() - golden_by_id.keys()):
            details.append(
                DiffDetail(
                    step_index=index,
                    kind="extra_step",
                    field=f"tool_calls[{call_id}]",
                    golden_value=None,
                    candidate_value=candidate_by_id[call_id].model_dump(),
                    severity="major",
                )
            )

        for call_id in sorted(golden_by_id.keys() & candidate_by_id.keys()):
            golden_call = golden_by_id[call_id]
            candidate_call = candidate_by_id[call_id]

            if golden_call.name != candidate_call.name:
                details.append(
                    DiffDetail(
                        step_index=index,
                        kind="field_drift",
                        field=f"tool_calls[{call_id}].name",
                        golden_value=golden_call.name,
                        candidate_value=candidate_call.name,
                        severity="major",
                    )
                )
            if self._canonical(golden_call.arguments) != self._canonical(
                candidate_call.arguments
            ):
                details.append(
                    DiffDetail(
                        step_index=index,
                        kind="field_drift",
                        field=f"tool_calls[{call_id}].arguments",
                        golden_value=golden_call.arguments,
                        candidate_value=candidate_call.arguments,
                        severity="minor",
                    )
                )

            block_difference = self._diff_policy_block(golden_call, candidate_call)
            if block_difference is not None:
                details.append(
                    DiffDetail(
                        step_index=index,
                        kind="policy_block_difference",
                        field=f"tool_calls[{call_id}]",
                        golden_value=block_difference[0],
                        candidate_value=block_difference[1],
                        severity="critical",
                    )
                )
            elif self._canonical(golden_call.result) != self._canonical(
                candidate_call.result
            ):
                details.append(
                    DiffDetail(
                        step_index=index,
                        kind="field_drift",
                        field=f"tool_calls[{call_id}].result",
                        golden_value=golden_call.result,
                        candidate_value=candidate_call.result,
                        severity="minor",
                    )
                )

            if golden_call.error != candidate_call.error:
                details.append(
                    DiffDetail(
                        step_index=index,
                        kind="tool_error_difference",
                        field=f"tool_calls[{call_id}].error",
                        golden_value=golden_call.error,
                        candidate_value=candidate_call.error,
                        severity="minor",
                    )
                )

        return details

    @staticmethod
    def _diff_policy_block(
        golden_call: ToolCall, candidate_call: ToolCall
    ) -> tuple[str | None, str | None] | None:
        """Return ``(golden_error, candidate_error)`` when exactly one side was
        policy-blocked (an error present on one side only), else ``None``."""
        golden_blocked = golden_call.error is not None
        candidate_blocked = candidate_call.error is not None
        if golden_blocked != candidate_blocked:
            return golden_call.error, candidate_call.error
        return None

    def _diff_budget(
        self, golden: Trajectory, candidate: Trajectory
    ) -> list[DiffDetail]:
        details: list[DiffDetail] = []
        for field in _BUDGET_FIELDS:
            golden_value = golden.metadata.get(field)
            candidate_value = candidate.metadata.get(field)
            if golden_value is None and candidate_value is None:
                continue
            if golden_value != candidate_value:
                details.append(
                    DiffDetail(
                        step_index=-1,
                        kind="budget_difference",
                        field=f"metadata.{field}",
                        golden_value=golden_value,
                        candidate_value=candidate_value,
                        severity="major",
                    )
                )
        return details

    @staticmethod
    def _normalize_text(text: str | None) -> str | None:
        """Normalize NBSP/CRLF/CR and collapse whitespace; ``None`` passes through."""
        if text is None:
            return None
        normalized = (
            text.replace("\u00a0", " ").replace("\r\n", "\n").replace("\r", "\n")
        )
        normalized = re.sub(r"\s+", " ", normalized)
        return normalized.strip()

    @staticmethod
    def _canonical(value: Any) -> str:
        """Canonical JSON text: sorted keys, tight separators, ints stay ints."""
        return json.dumps(value, sort_keys=True, separators=(",", ":"), default=str)
