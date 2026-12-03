//! Per-tenant token/cost budget accounting (Step 1 scaffold).
//!
//! All amounts are `u64` micro-cents (1 micro-cent = 1e-6 USD) — never
//! floats, per SPEC.md. The default in-memory `BTreeMap` backend keeps
//! tenants ordered and requires no external store; a durable backend swaps
//! in behind the same API later.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Serialize;

/// Default per-tenant budget in micro-cents. Matches the
/// `PROXY_DEFAULT_TOKEN_BUDGET_MICROCENTS` placeholder from the plan
/// (`.env.example`); env override lands with Step 2 wiring.
pub const DEFAULT_TOKEN_BUDGET_MICROCENTS: u64 = 1_000_000;

/// Placeholder rate applied to `estimated_tokens` in
/// [`BudgetTracker::check_and_consume`]. Step 2 replaces this with real
/// model-aware pricing.
pub const MICROCENTS_PER_TOKEN_PLACEHOLDER: u64 = 1;

/// Tenant used when a request carries no `x-tracevault-tenant` header.
pub const DEFAULT_TENANT: &str = "local";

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
    limit_microcents: u64,
    consumed: Mutex<BTreeMap<String, u64>>,
}

impl BudgetTracker {
    /// Build a tracker enforcing `limit_microcents` per tenant.
    pub fn new(limit_microcents: u64) -> Self {
        Self {
            limit_microcents,
            consumed: Mutex::new(BTreeMap::new()),
        }
    }

    /// Budget ceiling enforced per tenant.
    pub fn limit_microcents(&self) -> u64 {
        self.limit_microcents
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

    /// Check whether `tenant` may spend the cost of `estimated_tokens`, and
    /// consume it when it fits under the ceiling.
    ///
    /// # Errors
    /// Returns [`BudgetExceeded`] (without consuming anything) when the
    /// request would push the tenant past the limit or overflow the counter.
    pub fn check_and_consume(
        &self,
        tenant_id: &str,
        estimated_tokens: u64,
    ) -> Result<(), BudgetExceeded> {
        let requested = estimated_tokens.saturating_mul(MICROCENTS_PER_TOKEN_PLACEHOLDER);
        let mut consumed = self.consumed.lock().expect("budget mutex poisoned");
        let current = consumed.get(tenant_id).copied().unwrap_or(0);

        match current.checked_add(requested) {
            Some(new_total) if new_total <= self.limit_microcents => {
                consumed.insert(tenant_id.to_string(), new_total);
                Ok(())
            }
            _ => Err(BudgetExceeded {
                tenant: tenant_id.to_string(),
                limit_microcents: self.limit_microcents,
                consumed_microcents: current,
                requested_microcents: requested,
            }),
        }
    }
}
