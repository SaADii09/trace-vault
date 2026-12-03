//! Per-tenant token/cost budget accounting (Step 2).
//!
//! All amounts are `u64` micro-cents (1 micro-cent = 1e-6 USD) — never
//! floats, per SPEC.md. Cost is computed from token counts against a
//! per-model pricing table using integer math with checked/saturating
//! operations; unknown models price at the deterministic mock rate. The
//! default in-memory `BTreeMap` backend keeps tenants ordered and requires
//! no external store; a durable backend swaps in behind the same API later.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Serialize;

/// Default per-tenant budget in micro-cents. Matches the
/// `PROXY_DEFAULT_TOKEN_BUDGET_MICROCENTS` placeholder from the plan
/// (`.env.example`).
pub const DEFAULT_TOKEN_BUDGET_MICROCENTS: u64 = 1_000_000;

/// Tenant used when a request carries no `x-tracevault-tenant` header.
pub const DEFAULT_TENANT: &str = "local";

/// Pricing for one model, in micro-cents per 1,000 tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelPricing {
    /// Micro-cents charged per 1,000 prompt tokens.
    pub prompt_microcents_per_1k: u64,
    /// Micro-cents charged per 1,000 completion tokens.
    pub completion_microcents_per_1k: u64,
}

/// Per-model pricing table (micro-cents per 1,000 tokens).
pub const MODEL_PRICING: &[(&str, ModelPricing)] = &[
    (
        "gpt-4o",
        ModelPricing {
            prompt_microcents_per_1k: 250_000,
            completion_microcents_per_1k: 1_000_000,
        },
    ),
    (
        "gpt-4o-mini",
        ModelPricing {
            prompt_microcents_per_1k: 15_000,
            completion_microcents_per_1k: 60_000,
        },
    ),
    (
        "gpt-3.5-turbo",
        ModelPricing {
            prompt_microcents_per_1k: 50_000,
            completion_microcents_per_1k: 150_000,
        },
    ),
    (
        "claude-3-5-sonnet",
        ModelPricing {
            prompt_microcents_per_1k: 300_000,
            completion_microcents_per_1k: 1_500_000,
        },
    ),
    (
        "claude-3-5-haiku",
        ModelPricing {
            prompt_microcents_per_1k: 25_000,
            completion_microcents_per_1k: 125_000,
        },
    ),
    (
        "mock",
        ModelPricing {
            prompt_microcents_per_1k: 1,
            completion_microcents_per_1k: 1,
        },
    ),
];

/// Error returned by cost computation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetError {
    /// Token/cost multiplication overflowed `u64`.
    Overflow,
    /// No pricing row exists for the model (callers fall back to the mock
    /// rate rather than surfacing this).
    ModelNotFound(String),
}

impl std::fmt::Display for BudgetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Overflow => write!(f, "token cost computation overflowed u64 micro-cents"),
            Self::ModelNotFound(model) => {
                write!(f, "no pricing configured for model `{model}`")
            }
        }
    }
}

impl std::error::Error for BudgetError {}

/// Error returned when a tenant would exceed its remaining budget.
#[derive(Debug, Clone, Serialize)]
pub struct BudgetExceeded {
    /// Tenant that hit the ceiling.
    pub tenant: String,
    /// Tenant budget ceiling in micro-cents.
    pub limit_microcents: u64,
    /// Micro-cents already consumed before this request.
    pub consumed_microcents: u64,
    /// Micro-cents the rejected request attempted to add.
    pub requested_microcents: u64,
}

impl std::fmt::Display for BudgetExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "budget exceeded for tenant `{}`: {} + {} > {} micro-cents",
            self.tenant, self.consumed_microcents, self.requested_microcents, self.limit_microcents
        )
    }
}

impl std::error::Error for BudgetExceeded {}

/// In-memory per-tenant budget tracker (thread-safe).
#[derive(Debug)]
pub struct BudgetTracker {
    /// Default budget ceiling per tenant.
    limit_microcents: u64,
    /// Per-tenant ceilings overriding the default.
    tenant_limits: Mutex<BTreeMap<String, u64>>,
    /// Micro-cents consumed per tenant.
    consumed: Mutex<BTreeMap<String, u64>>,
}

/// Look up a model's pricing row.
fn pricing_for(model: &str) -> Option<&'static ModelPricing> {
    MODEL_PRICING
        .iter()
        .find(|(name, _)| *name == model)
        .map(|(_, pricing)| pricing)
}

/// The deterministic mock pricing row (fallback for unknown models).
fn mock_pricing() -> &'static ModelPricing {
    pricing_for("mock").expect("mock pricing row must exist")
}

/// Scale `tokens` at a per-1K rate with integer math (floors the result,
/// like the real billing APIs' integer micro-cent ledgers).
fn scaled_cost(tokens: u64, microcents_per_1k: u64) -> Result<u64, BudgetError> {
    let total = tokens
        .checked_mul(microcents_per_1k)
        .ok_or(BudgetError::Overflow)?;
    Ok(total / 1000)
}

impl BudgetTracker {
    /// Build a tracker enforcing `limit_microcents` per tenant by default.
    pub fn new(limit_microcents: u64) -> Self {
        Self {
            limit_microcents,
            tenant_limits: Mutex::new(BTreeMap::new()),
            consumed: Mutex::new(BTreeMap::new()),
        }
    }

    /// Default budget ceiling enforced per tenant.
    pub fn limit_microcents(&self) -> u64 {
        self.limit_microcents
    }

    /// Override the budget ceiling for one tenant.
    #[allow(dead_code)] // exercised by the Step 2 integration tests
    pub fn set_tenant_limit(&self, tenant: &str, limit_microcents: u64) {
        self.tenant_limits
            .lock()
            .expect("budget mutex poisoned")
            .insert(tenant.to_string(), limit_microcents);
    }

    /// Budget ceiling in force for `tenant` (override or default).
    pub fn effective_limit(&self, tenant: &str) -> u64 {
        self.tenant_limits
            .lock()
            .expect("budget mutex poisoned")
            .get(tenant)
            .copied()
            .unwrap_or(self.limit_microcents)
    }

    /// Micro-cents already consumed by `tenant` (0 if unknown).
    pub fn consumed_microcents(&self, tenant: &str) -> u64 {
        self.consumed
            .lock()
            .expect("budget mutex poisoned")
            .get(tenant)
            .copied()
            .unwrap_or(0)
    }

    /// Compute the micro-cent cost of `prompt_tokens` + `completion_tokens`
    /// for `model` using integer math.
    ///
    /// Unknown models price at the deterministic mock rate (logged), so only
    /// arithmetic overflow can error here.
    ///
    /// # Errors
    /// Returns [`BudgetError::Overflow`] when the micro-cent math exceeds
    /// `u64`.
    pub fn compute_cost(
        model: &str,
        prompt_tokens: u64,
        completion_tokens: u64,
    ) -> Result<u64, BudgetError> {
        let pricing = match pricing_for(model) {
            Some(pricing) => pricing,
            None => {
                let error = BudgetError::ModelNotFound(model.to_string());
                tracing::warn!(
                    target: "trace_vault::budget",
                    model,
                    error = %error,
                    "unknown model; pricing at the mock rate"
                );
                mock_pricing()
            }
        };
        let prompt_cost = scaled_cost(prompt_tokens, pricing.prompt_microcents_per_1k)?;
        let completion_cost = scaled_cost(completion_tokens, pricing.completion_microcents_per_1k)?;
        prompt_cost
            .checked_add(completion_cost)
            .ok_or(BudgetError::Overflow)
    }

    /// Check whether `tenant` may spend the cost of the given token counts
    /// for `model`, and consume it when it fits under the tenant's ceiling.
    ///
    /// # Errors
    /// Returns [`BudgetExceeded`] (without consuming anything) when the
    /// request would push the tenant past the limit or overflow the counter;
    /// overflow is reported with `requested_microcents = u64::MAX`.
    pub fn check_and_consume(
        &self,
        tenant_id: &str,
        model: &str,
        prompt_tokens: u64,
        completion_tokens: u64,
    ) -> Result<(), BudgetExceeded> {
        let requested = match Self::compute_cost(model, prompt_tokens, completion_tokens) {
            Ok(cost) => cost,
            Err(BudgetError::Overflow) => u64::MAX,
            Err(BudgetError::ModelNotFound(model)) => {
                // Defensive: compute_cost falls back to mock pricing, so this
                // arm should be unreachable; reject rather than panic.
                tracing::error!(
                    target: "trace_vault::budget",
                    model,
                    "unexpected model pricing failure; rejecting request"
                );
                u64::MAX
            }
        };

        let mut consumed = self.consumed.lock().expect("budget mutex poisoned");
        let current = consumed.get(tenant_id).copied().unwrap_or(0);
        let limit = self.effective_limit(tenant_id);

        match current.checked_add(requested) {
            Some(new_total) if new_total <= limit => {
                consumed.insert(tenant_id.to_string(), new_total);
                Ok(())
            }
            _ => Err(BudgetExceeded {
                tenant: tenant_id.to_string(),
                limit_microcents: limit,
                consumed_microcents: current,
                requested_microcents: requested,
            }),
        }
    }

    /// Estimate prompt tokens from `prompt_chars` (4 chars ≈ 1 token) and
    /// consume their cost for `model`.
    ///
    /// # Errors
    /// Returns [`BudgetExceeded`] under the same conditions as
    /// [`BudgetTracker::check_and_consume`].
    pub fn estimate_and_consume(
        &self,
        tenant_id: &str,
        model: &str,
        prompt_chars: u64,
    ) -> Result<(), BudgetExceeded> {
        let prompt_tokens = (prompt_chars / 4).max(1);
        self.check_and_consume(tenant_id, model, prompt_tokens, 0)
    }

    /// Step 1 placeholder call shape: consume `estimated_tokens` priced at
    /// the deterministic mock rate (4 chars ≈ 1 token). Retained until the
    /// Step 3 live upstream replaces the Step 1 handler; Step 2 code should
    /// call [`BudgetTracker::check_and_consume`] with a model name instead.
    #[allow(dead_code)] // Step 1 call shape; retired in Step 3
    pub fn check_and_consume_estimated_tokens(
        &self,
        tenant_id: &str,
        estimated_tokens: u64,
    ) -> Result<(), BudgetExceeded> {
        self.estimate_and_consume(tenant_id, "mock", estimated_tokens.saturating_mul(4))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: u64 = DEFAULT_TOKEN_BUDGET_MICROCENTS;

    #[test]
    fn test_budget_consume_within_limit() {
        let tracker = BudgetTracker::new(LIMIT);
        tracker
            .check_and_consume("t", "gpt-4o", 1000, 500)
            .expect("750k µ¢ fits under 1M");
        assert_eq!(tracker.consumed_microcents("t"), 750_000);
    }

    #[test]
    fn test_budget_reject_exceeds_limit() {
        let tracker = BudgetTracker::new(LIMIT);
        tracker
            .check_and_consume("t", "gpt-4o", 1000, 0)
            .expect("first 250k µ¢ fits");
        let error = tracker
            .check_and_consume("t", "gpt-4o", 100_000, 0)
            .unwrap_err();
        assert_eq!(error.requested_microcents, 25_000_000);
        assert_eq!(error.consumed_microcents, 250_000);
        assert_eq!(
            tracker.consumed_microcents("t"),
            250_000,
            "reject must not consume"
        );
    }

    #[test]
    fn test_budget_overflow_protection() {
        let tracker = BudgetTracker::new(LIMIT);
        assert!(BudgetTracker::compute_cost("gpt-4o", u64::MAX, 0).is_err());
        let error = tracker
            .check_and_consume("t", "gpt-4o", u64::MAX, u64::MAX)
            .unwrap_err();
        assert_eq!(error.requested_microcents, u64::MAX);
        assert_eq!(
            tracker.consumed_microcents("t"),
            0,
            "overflow must not consume"
        );
    }

    #[test]
    fn test_budget_tenant_isolation() {
        let tracker = BudgetTracker::new(LIMIT);
        tracker
            .check_and_consume("a", "gpt-4o", 3000, 0)
            .expect("tenant a first spend (750k µ¢)");
        tracker
            .check_and_consume("b", "gpt-4o", 3000, 0)
            .expect("tenant b is a separate counter");
        assert!(tracker.check_and_consume("a", "gpt-4o", 3000, 0).is_err());
        assert_eq!(
            tracker.consumed_microcents("b"),
            750_000,
            "b unaffected by a"
        );
    }

    #[test]
    fn test_budget_per_tenant_override() {
        let tracker = BudgetTracker::new(LIMIT);
        tracker.set_tenant_limit("small", 100_000);
        assert_eq!(tracker.effective_limit("small"), 100_000);
        assert_eq!(tracker.effective_limit("other"), LIMIT);
        assert!(tracker
            .check_and_consume("small", "gpt-4o", 1000, 0)
            .is_err());
        tracker
            .check_and_consume("other", "gpt-4o", 1000, 0)
            .expect("default limit applies to other tenants");
    }

    #[test]
    fn test_compute_cost_gpt4o() {
        assert_eq!(
            BudgetTracker::compute_cost("gpt-4o", 1000, 500).unwrap(),
            750_000
        );
    }

    #[test]
    fn test_compute_cost_unknown_model_fallback() {
        assert_eq!(
            BudgetTracker::compute_cost("not-a-model", 1000, 0).unwrap(),
            1,
            "unknown models price at the mock rate: 1 µ¢ per 1K tokens"
        );
    }

    #[test]
    fn test_check_and_consume_real_model() {
        let tracker = BudgetTracker::new(1_000_000);
        tracker
            .check_and_consume("t", "gpt-4o-mini", 10_000, 5_000)
            .expect("450k µ¢ fits");
        assert_eq!(tracker.consumed_microcents("t"), 450_000);
    }

    #[test]
    fn test_estimate_and_consume_fallback() {
        let tracker = BudgetTracker::new(LIMIT);
        tracker
            .estimate_and_consume("t", "mystery-model", 4000)
            .expect("unknown model falls back to mock pricing");
        assert_eq!(
            tracker.consumed_microcents("t"),
            1,
            "4000 chars ≈ 1000 tokens = 1 µ¢ at the mock rate"
        );
    }

    #[test]
    fn test_reconcile_completion_tokens_within_limit() {
        // Step 3 handler shape: pre-flight prompt charge, then post-flight
        // completion reconciliation from the usage the upstream reported.
        let tracker = BudgetTracker::new(LIMIT);
        tracker
            .check_and_consume("t", "gpt-4o", 2000, 0)
            .expect("pre-flight prompt charge (500k µ¢)");
        assert_eq!(tracker.consumed_microcents("t"), 500_000);

        tracker
            .check_and_consume("t", "gpt-4o", 0, 500)
            .expect("post-flight reconciliation (500k µ¢) fits");
        assert_eq!(
            tracker.consumed_microcents("t"),
            1_000_000,
            "prompt + completion land exactly on the ceiling"
        );
    }

    #[test]
    fn test_reconcile_completion_tokens_overage_logged() {
        // The tenant already spent 750k µ¢; the completion the upstream
        // returned costs 500k µ¢, so reconciliation cannot fit. The contract
        // is "log it and keep serving", not "fail the caller".
        let tracker = BudgetTracker::new(LIMIT);
        tracker
            .check_and_consume("t", "gpt-4o", 3000, 0)
            .expect("pre-flight prompt charge (750k µ¢)");

        let error = tracker
            .check_and_consume("t", "gpt-4o", 0, 500)
            .expect_err("500k µ¢ over 750k µ¢ used must not fit");
        assert_eq!(error.requested_microcents, 500_000);
        assert_eq!(error.consumed_microcents, 750_000);
        assert_eq!(
            error.limit_microcents, LIMIT,
            "the rejection carries the ceiling for the operator"
        );
        assert_eq!(
            tracker.consumed_microcents("t"),
            750_000,
            "a rejected reconciliation must not consume anything"
        );

        // A later pre-flight request for the same tenant is now blocked, which is
        // exactly the "future requests block" outcome in plan §3.3. Only 250k µ¢
        // of headroom is left, and this pre-flight wants 500k µ¢.
        assert!(
            tracker.check_and_consume("t", "gpt-4o", 2000, 0).is_err(),
            "future pre-flight requests must still be blocked"
        );
    }
}
