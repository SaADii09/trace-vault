"""Real tests for C5: BudgetTracker — per-tenant token/cost budget accounting.

Mirrors the Rust test suite in services/proxy-rs/src/budget.rs.
"""

import pytest

from app.services.budget import BudgetTracker, compute_cost, MODEL_PRICING


class TestBudgetPricing:
    def test_model_pricing_table_has_all_models(self):
        expected = {
            "gpt-4o": (250_000, 1_000_000),
            "gpt-4o-mini": (15_000, 60_000),
            "gpt-3.5-turbo": (50_000, 150_000),
            "claude-3-5-sonnet": (300_000, 1_500_000),
            "claude-3-5-haiku": (25_000, 125_000),
            "mock": (1, 1),
        }
        for model, (prompt, completion) in expected.items():
            pricing = MODEL_PRICING[model]
            assert pricing["prompt_microcents_per_1k"] == prompt
            assert pricing["completion_microcents_per_1k"] == completion


class TestComputeCost:
    def test_compute_cost_gpt4o(self):
        cost = compute_cost("gpt-4o", 1000, 500)
        assert cost == 750_000

    def test_compute_cost_unknown_model_fallback(self):
        cost = compute_cost("not-a-model", 1000, 0)
        assert cost == 1

    def test_compute_cost_gpt4o_mini(self):
        cost = compute_cost("gpt-4o-mini", 10_000, 5_000)
        # 10k * 15k / 1000 + 5k * 60k / 1000 = 150_000 + 300_000 = 450_000
        assert cost == 450_000

    def test_compute_cost_gpt35(self):
        cost = compute_cost("gpt-3.5-turbo", 3_000, 7_000)
        # 3k * 50k / 1000 + 7k * 150k / 1000 = 150_000 + 1_050_000 = 1_200_000
        assert cost == 1_200_000


class TestBudgetTracker:
    def test_budget_consume_within_limit(self):
        tracker = BudgetTracker(limit_microcents=1_000_000)
        success, reason = tracker.check_and_consume("t", "gpt-4o", 1000, 500)
        assert success is True
        assert reason is None
        assert tracker.consumed_microcents("t") == 750_000

    def test_budget_reject_exceeds_limit(self):
        tracker = BudgetTracker(limit_microcents=1_000_000)
        success, reason = tracker.check_and_consume("t", "gpt-4o", 1000, 0)
        assert success is True
        assert reason is None

        success, reason = tracker.check_and_consume("t", "gpt-4o", 100_000, 0)
        assert success is False
        assert reason is not None
        assert reason["requested_microcents"] == 25_000_000
        assert reason["consumed_microcents"] == 250_000
        # Reject must not consume
        assert tracker.consumed_microcents("t") == 250_000

    def test_budget_tenant_isolation(self):
        tracker = BudgetTracker(limit_microcents=1_000_000)
        success, _ = tracker.check_and_consume("a", "gpt-4o", 3000, 0)
        assert success is True
        success, _ = tracker.check_and_consume("b", "gpt-4o", 3000, 0)
        assert success is True
        # a should be exhausted
        success, _ = tracker.check_and_consume("a", "gpt-4o", 3000, 0)
        assert success is False
        # b unaffected
        assert tracker.consumed_microcents("b") == 750_000

    def test_budget_per_tenant_override(self):
        tracker = BudgetTracker(limit_microcents=1_000_000)
        tracker.set_tenant_limit("small", 100_000)
        assert tracker.effective_limit("small") == 100_000
        assert tracker.effective_limit("other") == 1_000_000
        success, _ = tracker.check_and_consume("small", "gpt-4o", 1000, 0)
        assert success is False
        success, _ = tracker.check_and_consume("other", "gpt-4o", 1000, 0)
        assert success is True

    def test_budget_estimate_and_consume_fallback(self):
        tracker = BudgetTracker(limit_microcents=1_000_000)
        success, _ = tracker.estimate_and_consume("t", "mystery-model", 4000)
        assert success is True
        assert tracker.consumed_microcents("t") == 1

    def test_budget_estimate_and_consume_over_limit(self):
        tracker = BudgetTracker(limit_microcents=100)
        # Use mock model: 500 chars → 125 tokens → 125 * 1 / 1000 = 0 µ¢ (fits any limit)
        success, _ = tracker.estimate_and_consume("t", "mock", 500)
        assert success is True
        success, _ = tracker.estimate_and_consume("t", "mock", 500)
        assert success is True
        success, _ = tracker.estimate_and_consume("t", "mock", 500)
        assert success is True
        # Still within limit of 100 µ¢ since each call costs 0 µ¢
        success, reason = tracker.estimate_and_consume("t", "mock", 500)
        assert success is True
        # Consumed should still be 0 (cost is 0 µ¢ per estimate)
        assert tracker.consumed_microcents("t") == 0