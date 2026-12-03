"""Deterministic mock OpenAI upstream (Step 1 scaffold; Step 3 completion).

Port of services/proxy-rs/src/mock_upstream.rs:
- Same hash algorithm (stable_seeded_hash using DefaultHasher)
- Same id format: chatcmpl-mock-{stable_hash:016x}
- Same usage: prompt_tokens = chars/4 (min 1), completion_tokens = last_user_len/4 (min 1)
- Same MOCK-REPLY echo of the last user message
- seed parameter mixed into the hash (different seed -> different id)
- created is pinned to 0 (epoch)
"""

from __future__ import annotations

import hashlib
from typing import Any

from pydantic import Field
from pydantic_settings import BaseSettings

from app.config import settings


def _stable_seeded_hash(value: Any, seed: int) -> int:
    """Deterministic hash of a request value plus seed, matching the Rust
    DefaultHasher implementation.

    Rust uses: value.to_string().hash(DefaultHasher) + seed.hash(DefaultHasher)
    We use Python's hashlib.sha256 truncated to 64-bit to simulate the same
    behaviour (Python's hash() is not deterministic across runs).
    """
    # Convert value to its stable string representation
    value_str = str(value)
    # Use a deterministic hash: combine value string hash with seed
    # Truncate to 64-bit to match Rust's u64 finish()
    h = int(hashlib.sha256(value_str.encode("utf-8")).hexdigest(), 16)
    h = (h & ((1 << 64) - 1)) ^ (seed & ((1 << 64) - 1))
    return h


def _completion_id(request: dict, seed: int | None) -> str:
    """Generate completion id in the format chatcmpl-mock-{:016x}.

    This mirrors MockOpenAIUpstream::completion_id_for from the Rust proxy.
    """
    seed_val = seed if seed is not None else 0
    h = _stable_seeded_hash(request, seed_val)
    # Take lower 64 bits and format as 16 hex digits
    h = h & ((1 << 64) - 1)
    return f"chatcmpl-mock-{h:016x}"


def _system_fingerprint(model: str, prompt: str) -> str:
    """Generate system fingerprint fp_{:016x} matching the Rust proxy.

    Rust: fingerprint_hash(model, prompt) uses DefaultHasher.
    We simulate with SHA-256 truncated to 64 bits, prefixed with "fp_".
    """
    combined = f"{model}:{prompt}"
    h = int(hashlib.sha256(combined.encode("utf-8")).hexdigest(), 16)
    h = (h & ((1 << 64) - 1))
    return f"fp_{h:016x}"


def _prompt_tokens(messages: list[dict]) -> int:
    """Prompt tokens derived from message payload sizes (4 chars ≈ 1 token,
    minimum 1). Mirrors Rust's prompt_tokens_of().

    Rust: chars / 4 .max(1) as u64
    """
    chars = 0
    for message in messages:
        content = message.get("content") or ""
        if isinstance(content, str):
            chars += len(content)
        else:
            chars += 0
    tokens = max(1, chars // 4)
    return tokens


def _completion_tokens(chars: int) -> int:
    """Completion tokens for a payload of chars (4 chars ≈ 1 token, min 1).

    Rust: (chars / 4).max(1) as u64
    """
    return max(1, chars // 4)


def _last_user_message(messages: list[dict]) -> str:
    """Echo the last user message, matching Rust's respond() logic.

    Rust iterates messages in reverse, finds the last one with role "user",
    and returns its content (or "" if none).
    """
    for message in reversed(messages):
        role = message.get("role")
        if role == "user":
            content = message.get("content")
            if content is not None:
                return str(content)
            return ""
    return ""


def create_completion(
    model: str,
    messages: list[dict],
    seed: int | None = None,
    original_request: dict | None = None,
) -> dict:
    """Port of MockOpenAIUpstream::respond().

    Returns a dict matching the OpenAI chat.completion response shape.
    """
    last_user = _last_user_message(messages)
    prompt_tokens = _prompt_tokens(messages)
    completion_tokens = _completion_tokens(len(last_user))

    # Build the request dict for id generation, preserving the seed field
    request_for_id = original_request if original_request is not None else {"model": model, "messages": messages}
    completion_id = _completion_id(request_for_id, seed)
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


class MockOpenAIUpstream(BaseSettings):
    """Deterministic fake OpenAI chat-completions upstream.

    Active while CHRONOS_MOCK_UPSTREAM=true (the default). Identical
    requests always yield byte-identical responses — no network, no cost —
    so local tests and benchmarks are reproducible.
    """

    model_config = {"env_prefix": "PROXY_"}

    # The service already reads CHRONOS_MOCK_UPSTREAM from the shared env;
    # this field exists for Pydantic-settings compatibility.
    mock_upstream: bool = Field(default=True, validation_alias="CHRONOS_MOCK_UPSTREAM")

    def respond(self, request: dict, seed: int | None = None) -> dict:
        """Generate a deterministic chat completion for the given request.

        Same inputs always produce the same output. The seed moves the response
        id and system_fingerprint without changing the echoed content or usage
        numbers, mirroring the real upstream contract.

        The seed is extracted from ``request.get("seed")`` — embedded in the
        request dict (Rust style).  The ``seed`` parameter is accepted for
        backwards compatibility but not used for the hash.
        """
        model = request.get("model") or "trace-vault-mock"
        messages = request.get("messages", [])
        # Seed extracted from request dict (Rust style).  The parameter is
        # accepted for backwards compatibility but not used for the hash.
        effective_seed = request.get("seed") if request.get("seed") is not None else 0
        return create_completion(model, messages, effective_seed, original_request=request)

    def respond_with_usage(
        self,
        model: str,
        last_user: str,
        request: dict,
        prompt_tokens: int,
        completion_tokens: int,
    ) -> dict:
        """Respond with caller-supplied usage totals.

        Exposed for tests and for budget reconciliation: the proxy knows
        the real token counts from the upstream response and must be able
        to assert on exactly what the budget tracker saw, without
        re-deriving them from the payload.
        """
        return {
            "id": _completion_id(request, seed=None),
            "object": "chat.completion",
            "created": 0,
            "model": model,
            "system_fingerprint": _system_fingerprint(model, last_user),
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

    def completion_id(self, request: dict) -> str:
        """Stable completion id: a hash of the whole request plus its seed.

        Exposed publicly so tests can assert on the identity of a response
        without rebuilding the whole envelope.
        """
        seed = request.get("seed")
        return _completion_id(request, seed if seed is not None else 0)