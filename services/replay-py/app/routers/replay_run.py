"""POST /replay/run endpoint (Step 1 scaffold stub).

The request contract is already validated against the ``Trajectory`` model;
the engine raises ``NotImplementedError`` until Step 5, which the router
surfaces as HTTP 501 so the stub behaviour is honest.
"""

from fastapi import APIRouter, HTTPException

from app.models.trajectory import Trajectory
from app.services.replay_engine import DeterministicReplayEngine

router = APIRouter(tags=["replay"])

# TODO(Step 5): build the engine from Settings (golden dir, thresholds, store)
# instead of a bare module-level instance.
engine = DeterministicReplayEngine()


@router.post("/replay/run")
async def replay_run(trajectory: Trajectory) -> Trajectory:
    """Stub: validate a trajectory payload and hand it to the replay engine."""
    try:
        return await engine.run(trajectory)
    except NotImplementedError as exc:
        raise HTTPException(status_code=501, detail=str(exc)) from exc
