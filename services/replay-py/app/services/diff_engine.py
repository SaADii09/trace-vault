"""Trajectory regression diff engine (Step 1 scaffold stub).

The real diffing logic lands in Step 5 (STEPS.md).
"""

from app.models.trajectory import DiffResult, Trajectory


class TrajectoryDiffEngine:
    """Compares a golden trajectory against a candidate one (stub).

    TODO(Step 5): implement step-by-step tool-call trace comparison:
      - match steps in order; flag missing/extra steps and tool-call
        argument/result mismatches,
      - compute a similarity score in [0.0, 1.0] and honour the configured
        ``diff_threshold`` when deciding ``is_match``,
      - emit structured per-step difference records in ``DiffResult``.
    """

    def __init__(self, diff_threshold: float = 0.01) -> None:
        """Store the similarity threshold used for the ``is_match`` verdict."""
        self.diff_threshold = diff_threshold

    async def diff(self, golden: Trajectory, candidate: Trajectory) -> DiffResult:
        """Diff ``golden`` against ``candidate`` and return a ``DiffResult``.

        Raises:
            NotImplementedError: until Step 5 implements real diff logic.
        """
        raise NotImplementedError(
            "TrajectoryDiffEngine.diff is a Step 1 scaffold stub; "
            "regression diffing logic is implemented in Step 5 (STEPS.md)."
        )
