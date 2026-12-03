"""Pydantic domain models for trajectory replay and diffing.

These are the Step 1 scaffold contracts; Step 5 fills in the engines that
consume and produce them.
"""

from typing import Any

from pydantic import BaseModel, Field


class ToolCall(BaseModel):
    """A single tool invocation captured inside a trajectory step."""

    id: str
    name: str
    arguments: dict[str, Any] = Field(default_factory=dict)
    result: Any = None
    duration_ms: float | None = None
    error: str | None = None


class Step(BaseModel):
    """One turn of an agent trajectory (an LLM message and/or tool calls)."""

    index: int = Field(ge=0)
    role: str  # e.g. "system" | "user" | "assistant" | "tool"
    content: str | None = None
    tool_calls: list[ToolCall] = Field(default_factory=list)


class Trajectory(BaseModel):
    """A recorded agent run: an ordered list of steps for one task."""

    id: str
    task: str
    model: str | None = None
    prompt_version: str | None = None
    policy_version: str | None = None
    steps: list[Step] = Field(default_factory=list)
    metadata: dict[str, Any] = Field(default_factory=dict)


class DiffResult(BaseModel):
    """Outcome of comparing a golden trajectory against a candidate one."""

    trajectory_id: str
    is_match: bool
    similarity: float = Field(ge=0.0, le=1.0)
    differences: list[dict[str, Any]] = Field(default_factory=list)
