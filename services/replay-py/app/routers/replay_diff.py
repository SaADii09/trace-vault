"""POST /replay/diff endpoint (Step 5).

Validates the golden/candidate payload against the pydantic models (FastAPI
returns 422 for malformed bodies) and hands the comparison to the diff
engine. The engine is pure and synchronous, so the handler is a plain sync
function: same inputs always produce the same ``DiffResult``.
"""

from fastapi import APIRouter
from pydantic import BaseModel

from app.config import settings
from app.models.trajectory import DiffResult, Trajectory
from app.services.diff_engine import TrajectoryDiffEngine

router = APIRouter(tags=["replay"])

# TODO(Step 5+): build the engine from Settings inside the app lifespan
# (dependency-injected) instead of a bare module-level instance.
engine = TrajectoryDiffEngine(diff_threshold=settings.diff_threshold)


class ReplayDiffRequest(BaseModel):
    """Request envelope: golden trajectory vs. candidate trajectory."""

    golden: Trajectory
    candidate: Trajectory


@router.post("/replay/diff")
def replay_diff(request: ReplayDiffRequest) -> DiffResult:
    """Compare the golden trajectory against the candidate one."""
    return engine.diff(golden=request.golden, candidate=request.candidate)
