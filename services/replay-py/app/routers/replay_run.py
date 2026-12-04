"""POST /replay/run endpoint (Step 5)."""

from fastapi import APIRouter, HTTPException, status
from typing import Optional

from pydantic import BaseModel, Field

from app.models.trajectory import Trajectory
from app.services.replay_engine import DeterministicReplayEngine

router = APIRouter(tags=["replay"])


class ReplayRunRequest(BaseModel):
    """Request envelope for POST /replay/run.

    trajectory_id: required - uuid of the golden trajectory to replay.
    candidate_prompt_version: required - the prompt version to apply.
    candidate_policy_version: required - the policy version to apply.
    seed: optional - override seed (defaults to golden's seed or 42).
    override_model: optional - override model (defaults to golden's model).
    """

    trajectory_id: str = Field(
        ..., description="UUID of the golden trajectory to replay"
    )
    candidate_prompt_version: str = Field(
        ..., description="Candidate prompt version to apply"
    )
    candidate_policy_version: str = Field(
        ..., description="Candidate policy version to apply"
    )
    seed: Optional[int] = Field(
        default=None, description="Override seed; uses golden's seed or 42 if not set"
    )
    override_model: Optional[str] = Field(
        default=None, description="Override model; uses golden's model if not set"
    )


# Module-level engine instance (lazy-initialisable; could be injected via Settings later)
engine = DeterministicReplayEngine()


@router.post("/replay/run", response_model=Trajectory, status_code=status.HTTP_200_OK)
async def replay_run(request: ReplayRunRequest) -> Trajectory:
    """Replay a golden trajectory with candidate prompt/policy versions.

    Returns:
        200: Replayed Trajectory with updated prompt/policy versions and new trace_id in metadata.

    Errors:
        404: Unknown trajectory_id (golden not found).
        422: Malformed payload (validation error from pydantic).
    """
    # Look up the golden trajectory by id
    golden = engine._get_golden(request.trajectory_id)  # type: ignore[attr-defined]

    if golden is None:
        raise HTTPException(
            status_code=status.HTTP_404_NOT_FOUND,
            detail={
                "error": "unknown_trajectory_id",
                "message": f"Golden trajectory '{request.trajectory_id}' not found",
            },
        )

    # Deep copy so we don't mutate the original golden
    import copy

    candidate = copy.deepcopy(golden)

    # Apply candidate prompt/policy versions
    candidate.prompt_version = request.candidate_prompt_version
    candidate.policy_version = request.candidate_policy_version

    # Apply seed override if provided
    if request.seed is not None:
        # Note: the engine's run() reads seed from trajectory.metadata;
        # we set it here if the caller overrode it.
        candidate.metadata["seed"] = request.seed

    # Apply model override if provided
    if request.override_model is not None:
        candidate.model = request.override_model

    # Run the engine
    replayed = engine.run(candidate)

    return replayed
