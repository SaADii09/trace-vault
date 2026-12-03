"""POST /replay/diff endpoint (Step 1 scaffold stub).

The request contract (golden vs. candidate trajectories) is already validated
against the pydantic models; the engine raises ``NotImplementedError`` until
Step 5, which the router surfaces as HTTP 501 so the stub behaviour is honest.
"""

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel

from app.config import settings
from app.models.trajectory import DiffResult, Trajectory
from app.services.diff_engine import TrajectoryDiffEngine

router = APIRouter(tags=["replay"])

# TODO(Step 5): build the engine from Settings inside the app lifespan
# (dependency-injected) instead of a bare module-level instance.
engine = TrajectoryDiffEngine(diff_threshold=settings.diff_threshold)


class ReplayDiffRequest(BaseModel):
    """Request envelope: golden trajectory vs. candidate trajectory."""

    golden: Trajectory
    candidate: Trajectory


@router.post("/replay/diff")
async def replay_diff(request: ReplayDiffRequest) -> DiffResult:
    """Stub: validate the diff payload and hand it to the diff engine."""
    try:
        return await engine.diff(golden=request.golden, candidate=request.candidate)
    except NotImplementedError as exc:
        raise HTTPException(status_code=501, detail=str(exc)) from exc
