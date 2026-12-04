"""Deterministic replay engine for TraceVault Step 5.

Port of the deterministic subset of policy logic from services/proxy-py as pure Python.
No runtime dependency on proxy-rs or proxy-py — uses frozen versioned snapshots
(golden policies + mock responses) keyed by prompt/policy version.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
from typing import Any, Dict, List, Optional

import re

from app.config import settings
from app.models.trajectory import ToolCall, Trajectory, Step


# ---------------------------------------------------------------------------
# Golden trajectories directory (lazy-loaded by id)
# ---------------------------------------------------------------------------

# Golden trajectories directory (configurable via Settings, resolved relative to __file__)


def _get_golden_dir() -> Path:
    """Return the golden trajectories directory.

    ``Settings.golden_trajectories_dir`` is resolved relative to the service
    root (``services/replay-py``) unless it is absolute, so the default
    ``golden/trajectories`` works from any working directory.
    """
    golden_dir = Path(settings.golden_trajectories_dir)
    if not golden_dir.is_absolute():
        golden_dir = Path(__file__).resolve().parent.parent.parent / golden_dir
    return golden_dir


_loaded_golden: Dict[str, Trajectory] = None


def _load_golden_by_id(trajectory_id: str) -> Optional[Trajectory]:
    """Load a golden trajectory by id from the JSON fixtures (lazy, not at startup)."""
    global _loaded_golden

    if _loaded_golden is not None:
        return _loaded_golden.get(trajectory_id)

    _loaded_golden = {}

    golden_dir = _get_golden_dir()
    if not golden_dir.is_dir():
        return None

    for json_file in sorted(golden_dir.glob("*.json")):
        trajectory_id = json_file.stem
        try:
            data = json.loads(json_file.read_text(encoding="utf-8"))
            trajectory = Trajectory.model_validate(data)
            _loaded_golden[trajectory_id] = trajectory
        except Exception:
            # Skip malformed goldens rather than crashing startup
            continue

    return _loaded_golden.get(trajectory_id)


# ---------------------------------------------------------------------------
# Frozen policy snapshot v1.0.0 (ported from proxy-py app/services/policy_engine.py)
# ---------------------------------------------------------------------------

_SHELL_PATTERNS = [
    re.compile(r"rm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+\S+"),
    re.compile(r"curl\s+\S+\s*\|\s*(ba|z)?sh"),
    re.compile(r"\bmkfs(\.[a-z0-9]+)?\b"),
    re.compile(r"\bdd\b[^|;&]*\bof=/dev/"),
    re.compile(r"\bchmod\s+(-R\s+)?777\b"),
]

_SQL_PATTERNS = [
    re.compile(r"(?i)\bDROP\s+TABLE\b"),
    re.compile(r"(?i)DELETE\s+FROM\s+\S+\s*;"),
    re.compile(r"(?i)\bTRUNCATE\s+TABLE\b"),
    re.compile(r"(?i)\bDROP\s+(DATABASE|SCHEMA)\b"),
]

_TOOL_CALL_KEYWORDS = {
    "shell": ["shell", "exec", "command"],
    "sql": ["sql", "query", "database"],
    "file_write": ["write", "file"],
    "network_egress": ["http", "fetch", "curl", "request"],
}


def _looks_like_shell(payload: str) -> bool:
    """Shell-verb shape heuristic: known shell verb bounded by line start, whitespace,
    quote, bracket, or path separator, followed by whitespace or end of input."""
    return any(r.search(payload) for r in _SHELL_PATTERNS)


def _looks_like_sql(payload: str) -> bool:
    """SQL shape heuristic: a denylisted SQL keyword on a word boundary."""
    return any(r.search(payload) for r in _SQL_PATTERNS)


def _tool_call_matches(
    rule_keyword_list: List[str],
    argument_fields: List[str],
    value_regexes: List,
    tool_name: str,
    payload: str,
) -> bool:
    """Check one compiled tool-call rule against tool_name and payload JSON."""
    lowered = tool_name.lower()
    if not any(kw in lowered for kw in rule_keyword_list):
        return False
    try:
        import json as _json

        value = _json.loads(payload) if isinstance(payload, str) else payload
    except (_json.JSONDecodeError, Exception):
        return False
    arguments = value.get("arguments") if isinstance(value, dict) else None
    if arguments is None:
        arguments = value
    for field in argument_fields:
        if field in arguments:
            field_value = arguments[field]
            if isinstance(field_value, str):
                for re_pattern in value_regexes:
                    if re_pattern.search(field_value) is not None:
                        return True
    return False


# Frozen policy snapshot v1.0.0
_SHELL_RULES = [
    {
        "id": "shell-rm-rf",
        "description": "Recursive force delete",
        "regex": re.compile(r"rm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+\S+"),
    },
    {
        "id": "shell-curl-pipe-sh",
        "description": "Remote script piped into a shell",
        "regex": re.compile(r"curl\s+\S+\s*\|\s*(ba|z)?sh"),
    },
    {
        "id": "shell-mkfs",
        "description": "Filesystem format",
        "regex": re.compile(r"\bmkfs(\.[a-z0-9]+)?\b"),
    },
    {
        "id": "shell-dd-of-disk",
        "description": "Raw disk overwrite via dd",
        "regex": re.compile(r"\bdd\b[^|;&]*\bof=/dev/"),
    },
    {
        "id": "shell-chmod-777",
        "description": "World-writable permission change",
        "regex": re.compile(r"\bchmod\s+(-R\s+)?777\b"),
    },
]

_SQL_RULES = [
    {
        "id": "sql-drop-table",
        "description": "DROP TABLE statement",
        "regex": re.compile(r"(?i)\bDROP\s+TABLE\b"),
    },
    {
        "id": "sql-delete-unbounded",
        "description": "DELETE without a WHERE clause",
        "regex": re.compile(r"(?i)DELETE\s+FROM\s+\S+\s*;"),
    },
    {
        "id": "sql-truncate-table",
        "description": "TRUNCATE TABLE statement",
        "regex": re.compile(r"(?i)\bTRUNCATE\s+TABLE\b"),
    },
    {
        "id": "sql-drop-database",
        "description": "DROP DATABASE/SCHEMA statement",
        "regex": re.compile(r"(?i)\bDROP\s+(DATABASE|SCHEMA)\b"),
    },
]

_TOOL_CALL_RULES = [
    {
        "id": "tool-shell-exec",
        "description": "Shell command execution via tool argument",
        "tool_name_keywords": ["shell", "exec", "command"],
        "argument_fields": ["command"],
        "value_regexes": [
            re.compile(r"rm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+\S+"),
            re.compile(r"curl\s+\S+\s*\|\s*(ba|z)?sh"),
            re.compile(r"\bmkfs(\.[a-z0-9]+)?\b"),
            re.compile(r"\bdd\b[^|;&]*\bof=/dev/"),
            re.compile(r"\bchmod\s+(-R\s+)?777\b"),
        ],
    },
    {
        "id": "tool-sql-exec",
        "description": "SQL execution via tool argument",
        "tool_name_keywords": ["sql", "query", "database"],
        "argument_fields": ["query", "statement"],
        "value_regexes": [
            re.compile(r"(?i)\bDROP\s+TABLE\b"),
            re.compile(r"(?i)DELETE\s+FROM\s+\S+\s*;"),
            re.compile(r"(?i)\bTRUNCATE\s+TABLE\b"),
            re.compile(r"(?i)\bDROP\s+(DATABASE|SCHEMA)\b"),
        ],
    },
    {
        "id": "tool-file-write-sensitive",
        "description": "File write to a sensitive path",
        "tool_name_keywords": ["write", "file"],
        "argument_fields": ["path"],
        "value_regexes": [re.compile(r"(?i)(/etc/|/root/|\.ssh/|\.env\b|id_rsa)")],
    },
    {
        "id": "tool-network-egress",
        "description": "Network egress (URL allowlist lands in a later step)",
        "tool_name_keywords": ["http", "fetch", "curl", "request"],
        "argument_fields": ["url"],
        "value_regexes": [],
    },
]


def _policy_evaluate(tool_name: Optional[str], payload: str) -> dict:
    """Evaluate policy against a tool call payload. Returns {'allow': bool, 'reasons': list[str]}."""
    reasons: List[str] = []
    allow = True

    # 1. Shell denylist on command-shaped payloads
    if _looks_like_shell(payload):
        for rule in _SHELL_RULES:
            if rule["regex"].search(payload) is not None:
                allow = False
                reasons.append(f"shell denylist: {rule['id']} ({rule['description']})")
                break

    # 2. SQL denylist on query-shaped payloads
    if _looks_like_sql(payload):
        for rule in _SQL_RULES:
            if rule["regex"].search(payload) is not None:
                allow = False
                reasons.append(f"sql denylist: {rule['id']} ({rule['description']})")
                break

    # 3. Tool-call denylist on MCP tool invocations
    if tool_name is not None:
        for rule in _TOOL_CALL_RULES:
            if _tool_call_matches(
                rule["tool_name_keywords"],
                rule["argument_fields"],
                rule["value_regexes"],
                tool_name,
                payload,
            ):
                allow = False
                reasons.append(
                    f"tool-call denylist: {rule['id']} ({rule['description']})"
                )
                break

    return {"allow": allow, "reasons": reasons}


# ---------------------------------------------------------------------------
# Integer micro-cents cost math (ported from proxy-py app/services/budget.py)
# ---------------------------------------------------------------------------

_MODEL_PRICING: Dict[str, Dict[str, int]] = {
    "gpt-4o": {
        "prompt_microcents_per_1k": 250_000,
        "completion_microcents_per_1k": 1_000_000,
    },
    "gpt-4o-mini": {
        "prompt_microcents_per_1k": 15_000,
        "completion_microcents_per_1k": 60_000,
    },
    "gpt-3.5-turbo": {
        "prompt_microcents_per_1k": 50_000,
        "completion_microcents_per_1k": 150_000,
    },
    "mock": {"prompt_microcents_per_1k": 1, "completion_microcents_per_1k": 1},
}


def _pricing_for(model: str) -> Dict[str, int]:
    """Look up a model's pricing row, falling back to mock pricing."""
    return _MODEL_PRICING.get(model, _MODEL_PRICING["mock"])


def _scaled_cost(tokens: int, microcents_per_1k: int) -> int:
    """Scale tokens at a per-1K rate with integer math (floor the result)."""
    return (tokens * microcents_per_1k) // 1000


def _compute_cost(model: str, prompt_tokens: int, completion_tokens: int) -> int:
    """Compute the micro-cent cost of prompt + completion tokens for model."""
    pricing = _pricing_for(model)
    prompt_cost = _scaled_cost(prompt_tokens, pricing["prompt_microcents_per_1k"])
    completion_cost = _scaled_cost(
        completion_tokens, pricing["completion_microcents_per_1k"]
    )
    return prompt_cost + completion_cost


# ---------------------------------------------------------------------------
# Deterministic hash using seed + step_index (stable seeded hash)
# ---------------------------------------------------------------------------


def _stable_seeded_hash(value: Any, seed: int) -> int:
    """Deterministic hash of a value plus seed, matching Rust DefaultHasher behaviour.

    Uses SHA-256 truncated to 64 bits, combined with XOR of seed.
    """
    value_str = str(value)
    h = int(hashlib.sha256(value_str.encode("utf-8")).hexdigest(), 16)
    h = (h & ((1 << 64) - 1)) ^ (seed & ((1 << 64) - 1))
    return h


def _completion_id(request: dict, seed: int) -> str:
    """Generate completion id in format chatcmpl-mock-{:016x}."""
    h = _stable_seeded_hash(request, seed)
    h = h & ((1 << 64) - 1)
    return f"chatcmpl-mock-{h:016x}"


def _system_fingerprint(model: str, prompt: str) -> str:
    """Generate system fingerprint fp_{:016x}."""
    combined = f"{model}:{prompt}"
    h = int(hashlib.sha256(combined.encode("utf-8")).hexdigest(), 16)
    h = h & ((1 << 64) - 1)
    return f"fp_{h:016x}"


def _prompt_tokens(messages: List[dict]) -> int:
    """Prompt tokens derived from message payload sizes (4 chars ≈ 1 token, minimum 1)."""
    chars = 0
    for message in messages:
        content = message.get("content") or ""
        if isinstance(content, str):
            chars += len(content)
    return max(1, chars // 4)


def _completion_tokens(chars: int) -> int:
    """Completion tokens for a payload of chars (4 chars ≈ 1 token, min 1)."""
    return max(1, chars // 4)


def _last_user_message(messages: List[dict]) -> str:
    """Echo the last user message, matching Rust's respond() logic."""
    for message in reversed(messages):
        role = message.get("role")
        if role == "user":
            content = message.get("content")
            if content is not None:
                return str(content)
            return ""
    return ""


def _create_mock_completion(model: str, messages: List[dict], seed: int) -> dict:
    """Port of MockOpenAIUpstream::respond() — deterministic mock completion."""
    last_user = _last_user_message(messages)
    prompt_tokens = _prompt_tokens(messages)
    completion_tokens = _completion_tokens(len(last_user))

    completion_id = _completion_id({"model": model, "messages": messages}, seed)
    system_fingerprint = _system_fingerprint(model, last_user)

    return {
        "id": completion_id,
        "object": "chat.completion",
        "created": 0,
        "model": model,
        "system_fingerprint": system_fingerprint,
        "choices": [
            {
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": f"MOCK-REPLY: {last_user}",
                },
                "finish_reason": "stop",
            }
        ],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens,
        },
    }


# ---------------------------------------------------------------------------
# DeterministicReplayEngine
# ---------------------------------------------------------------------------


class DeterministicReplayEngine:
    """Replays a recorded trajectory deterministically against candidate prompt/policy versions.

    Determinism mechanics:
      - Fixed seeds (seed + step_index per step)
      - created = 0 (no wall-clock time)
      - No network access (mock upstream / recorded tool results)
      - Steps processed in index order
      - Integer micro-cents only cost math
      - Canonical JSON (sort_keys=True, tight separators) for comparisons
    """

    def __init__(self) -> None:
        """Initialize the engine with no I/O; goldens loaded lazily on first run."""
        self._golden_cache: Dict[str, Trajectory] = {}

    def _get_golden(self, trajectory_id: str) -> Optional[Trajectory]:
        """Load a golden trajectory by id, with process-level caching."""
        if trajectory_id in self._golden_cache:
            return self._golden_cache[trajectory_id]

        trajectory = _load_golden_by_id(trajectory_id)
        if trajectory is not None:
            self._golden_cache[trajectory_id] = trajectory
        return trajectory

    def _deterministic_mock_response(
        self, model: str, messages: List[dict], seed: int, step_index: int
    ) -> dict:
        """Generate a deterministic mock completion using seed+step_index."""
        run_seed = seed + step_index
        return _create_mock_completion(model, messages, run_seed)

    def _apply_policy(self, tool_name: Optional[str], payload: str) -> dict:
        """Apply the frozen v1.0.0 policy evaluation to a tool call."""
        return _policy_evaluate(tool_name, payload)

    def _compute_step_cost(
        self, model: str, prompt_tokens: int, completion_tokens: int
    ) -> int:
        """Compute micro-cent cost using integer math only."""
        return _compute_cost(model, prompt_tokens, completion_tokens)

    def run(self, trajectory: Trajectory) -> Trajectory:
        """Replay a trajectory deterministically and return a new Trajectory with
        updated prompt/policy versions and a new trace_id in metadata.

        Args:
            trajectory: The golden trajectory to replay.

        Returns:
            A new Trajectory with candidate prompt/policy versions applied,
            new mock tool call results, and metadata updated with trace_id,
            total_cost_microcents, and budget_remaining_microcents.
        """
        new_steps: List[Step] = []
        total_cost_microcents = 0

        # Process steps in index order
        for step in trajectory.steps:
            # Determine mock responses for this step's tool calls
            new_tool_calls: List[ToolCall] = []

            for tool_call in step.tool_calls:
                # Build mock upstream response using seed+step_index determinism
                model = trajectory.model or "gpt-4o-mini"

                # Generate deterministic mock response
                # Use step content/role to reconstruct messages minimal representation
                mock_response = self._deterministic_mock_response(
                    model,
                    [{"role": step.role, "content": step.content or ""}],
                    trajectory.metadata.get("seed", 42),
                    step.index,
                )

                # Compute tool call result from mock response
                new_arguments = dict(tool_call.arguments) if tool_call.arguments else {}

                # Apply policy evaluation
                policy_result = self._apply_policy(
                    tool_call.name, json.dumps(new_arguments, sort_keys=True)
                )

                # Determine the result based on policy
                if not policy_result["allow"]:
                    # Policy blocked - return error result
                    new_result = {
                        "error": f"Policy blocked: {', '.join(policy_result['reasons'])}"
                    }
                    new_duration_ms = 0.0
                else:
                    # Policy allowed - generate mock completion result
                    new_result = {
                        "id": mock_response["id"],
                        "object": mock_response["object"],
                        "created": mock_response["created"],
                        "model": mock_response["model"],
                        "system_fingerprint": mock_response["system_fingerprint"],
                        "choices": mock_response["choices"],
                        "usage": mock_response["usage"],
                    }
                    new_duration_ms = 0.0

                # Compute cost for this tool call using mock usage token counts
                usage = mock_response.get("usage", {})
                prompt_tokens = usage.get("prompt_tokens", 0)
                completion_tokens = usage.get("completion_tokens", 0)
                call_cost = self._compute_step_cost(
                    model, prompt_tokens, completion_tokens
                )
                total_cost_microcents += call_cost

                # Build new ToolCall with deterministic results
                new_tool_call = ToolCall(
                    id=mock_response["id"],
                    name=tool_call.name,
                    arguments=new_arguments,
                    result=new_result,
                    duration_ms=new_duration_ms,
                    error=None if policy_result["allow"] else "policy_blocked",
                )
                new_tool_calls.append(new_tool_call)

            # Build new step with (possibly modified) tool calls
            new_step = Step(
                index=step.index,
                role=step.role,
                content=step.content,
                tool_calls=new_tool_calls,
            )
            new_steps.append(new_step)

        # Compute overall trajectory metadata
        seed = trajectory.metadata.get("seed", 42)
        trace_id = f"trace-{hashlib.sha256(f'{trajectory.id}:{seed}'.encode()).hexdigest()[:12]}"

        # Update prompt_version and policy_version to candidate values
        new_prompt_version = trajectory.metadata.get(
            "candidate_prompt_version", trajectory.prompt_version or "v1.0.0"
        )
        new_policy_version = trajectory.metadata.get(
            "candidate_policy_version", trajectory.policy_version or "v1.0.0"
        )

        # Build new trajectory with updated metadata
        new_metadata = {
            "tenant": trajectory.metadata.get("tenant", "trace-vault"),
            "seed": seed,
            "total_cost_microcents": total_cost_microcents,
            "budget_remaining_microcents": int(max(0, 10000 - total_cost_microcents)),
            "policy_version": new_policy_version,
            "candidate_prompt_version": new_prompt_version,
            "candidate_policy_version": new_policy_version,
            "trace_id": trace_id,
        }

        # Use the model from the original trajectory or a candidate override
        new_model = trajectory.metadata.get(
            "override_model", trajectory.model or "gpt-4o-mini"
        )

        new_trajectory = Trajectory(
            id=trajectory.id,
            task=trajectory.task,
            model=new_model,
            prompt_version=new_prompt_version,
            policy_version=new_policy_version,
            steps=new_steps,
            metadata=new_metadata,
        )

        return new_trajectory
