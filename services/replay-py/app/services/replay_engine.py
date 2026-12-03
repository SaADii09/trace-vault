"""Deterministic replay engine (Step 1 scaffold stub).

The real deterministic replay logic lands in Step 5 (STEPS.md).
"""

from app.models.trajectory import Trajectory


class DeterministicReplayEngine:
    """Replays a recorded trajectory deterministically (stub).

    TODO(Step 5): implement deterministic re-execution of a golden
    trajectory against a candidate prompt/policy version:
      - fixed seeds and frozen clocks (no wall-clock time in outputs),
      - no network access (mock upstream / recorded tool results),
      - returns a replayed ``Trajectory`` comparable by the diff engine.
    """

    async def run(self, trajectory: Trajectory) -> Trajectory:
        """Replay ``trajectory`` and return the resulting trajectory.

        Raises:
            NotImplementedError: until Step 5 implements real replay logic.
        """
        raise NotImplementedError(
            "DeterministicReplayEngine.run is a Step 1 scaffold stub; "
            "deterministic replay logic is implemented in Step 5 (STEPS.md)."
        )
