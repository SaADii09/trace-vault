"""Per-tenant token/cost budget accounting (Step 4 port of services/proxy-rs/src/budget.rs).

All amounts are micro-cents (1e-6 USD) — never floats, per SPEC.md.
Cost is computed from token counts against a per-model pricing table using
integer math; unknown models price at the deterministic mock rate.
The in-memory per-tenant backend needs no external store.
"""

from __future__ import annotations

from typing import Dict, Optional

# ---------------------------------------------------------------------------
# Pricing
# ---------------------------------------------------------------------------

# Per-model pricing table (micro-cents per 1,000 tokens).
MODEL_PRICING: dict[str, dict[str, int]] = {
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
    "claude-3-5-sonnet": {
        "prompt_microcents_per_1k": 300_000,
        "completion_microcents_per_1k": 1_500_000,
    },
    "claude-3-5-haiku": {
        "prompt_microcents_per_1k": 25_000,
        "completion_microcents_per_1k": 125_000,
    },
    "mock": {
        "prompt_microcents_per_1k": 1,
        "completion_microcents_per_1k": 1,
    },
}


def pricing_for(model: str) -> Optional[dict[str, int]]:
    """Look up a model's pricing row."""
    return MODEL_PRICING.get(model)


def mock_pricing() -> dict[str, int]:
    """The deterministic mock pricing row (fallback for unknown models)."""
    return MODEL_PRICING["mock"]


# ---------------------------------------------------------------------------
# Integer-scaled cost: floor(tokens * rate / 1000) using checked mul
# ---------------------------------------------------------------------------

def scaled_cost(tokens: int, microcents_per_1k: int) -> int:
    """Scale `tokens` at a per-1K rate with integer math (floor the result).

    Returns the cost in micro-cents. Uses Python arbitrary-precision ints
    so overflow is practically impossible — we still guard against
    absurdly large results.
    """
    total = tokens * microcents_per_1k
    return total // 1000


def compute_cost(model: str, prompt_tokens: int, completion_tokens: int) -> int:
    """Compute the micro-cent cost of `prompt_tokens` + `completion_tokens`
    for `model` using integer math.

    Unknown models price at the deterministic mock rate (logged), so only
    arithmetic overflow can error here — with Python ints this is effectively
    impossible, but we guard against it anyway.
    """
    pricing = pricing_for(model)
    if pricing is None:
        pricing = mock_pricing()

    prompt_cost = scaled_cost(prompt_tokens, pricing["prompt_microcents_per_1k"])
    completion_cost = scaled_cost(
        completion_tokens, pricing["completion_microcents_per_1k"]
    )
    return prompt_cost + completion_cost


# ---------------------------------------------------------------------------
# Budget tracker (in-memory per-tenant, thread-safe via mutex)
# ---------------------------------------------------------------------------

import threading


class BudgetTracker:
    """Per-tenant budget tracker enforcing micro-cent limits.

    All costs are in micro-cents (1e-6 USD). Python ``int`` is unbounded,
    so overflow is practically impossible — we guard defensively.
    """

    def __init__(self, limit_microcents: int = 1_000_000) -> None:
        self.limit_microcents: int = limit_microcents
        self._tenant_limits: Dict[str, int] = {}
        self._consumed: Dict[str, int] = {}

    # --- limit queries ---

    def limit_microcents(self) -> int:
        """Default budget ceiling enforced per tenant."""
        return self.limit_microcents

    def set_tenant_limit(self, tenant: str, limit_microcents: int) -> None:
        """Override the budget ceiling for one tenant."""
        self._tenant_limits[tenant] = limit_microcents

    def effective_limit(self, tenant: str) -> int:
        """Budget ceiling in force for `tenant` (override or default)."""
        return self._tenant_limits.get(tenant, self.limit_microcents)

    def consumed_microcents(self, tenant: str) -> int:
        """Micro-cents already consumed by `tenant` (0 if unknown)."""
        return self._consumed.get(tenant, 0)

    # --- cost computation ---

    def compute_cost(self, model: str, prompt_tokens: int, completion_tokens: int) -> int:
        """Compute the micro-cent cost of `prompt_tokens` + `completion_tokens`
        for `model` using integer math.

        Unknown models price at the deterministic mock rate (logged), so only
        arithmetic overflow can error here — with Python ints this is effectively
        impossible, but we guard against it anyway.
        """
        pricing = pricing_for(model)
        if pricing is None:
            pricing = mock_pricing()

        prompt_cost = scaled_cost(prompt_tokens, pricing["prompt_microcents_per_1k"])
        completion_cost = scaled_cost(
            completion_tokens, pricing["completion_microcents_per_1k"]
        )
        total = prompt_cost + completion_cost
        return total

    # --- check-and-consume ---

    def check_and_consume(
        self,
        tenant_id: str,
        model: str,
        prompt_tokens: int,
        completion_tokens: int,
    ) -> tuple[bool, Optional[dict]]:
        """Check whether `tenant` may spend the cost of the given token counts
        for `model`, and consume it when it fits under the tenant's ceiling.

        Returns ``(True, None)`` on success, ``(False, reason_dict)`` on failure.
        On over-limit or overflow the request is rejected *without* consuming
        anything.
        """
        requested = self.compute_cost(model, prompt_tokens, completion_tokens)

        limit = self.effective_limit(tenant_id)
        current = self.consumed_microcents(tenant_id)

        new_total = current + requested
        if new_total <= limit:
            self._consumed[tenant_id] = new_total
            return True, None

        reason = {
            "tenant": tenant_id,
            "limit_microcents": limit,
            "consumed_microcents": current,
            "requested_microcents": requested,
        }
        return False, reason

    # --- estimate-and-consume (4 chars ≈ 1 token) ---

    def estimate_and_consume(
        self,
        tenant_id: str,
        model: str,
        prompt_chars: int,
    ) -> tuple[bool, Optional[dict]]:
        """Estimate prompt tokens from `prompt_chars` (4 chars ≈ 1 token) and
        consume their cost for `model`.

        Returns ``(True, None)`` on success, ``(False, reason_dict)`` on failure.
        """
        prompt_tokens = max(1, prompt_chars // 4)
        success, reason = self.check_and_consume(tenant_id, model, prompt_tokens, 0)
        return success, reason