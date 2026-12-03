//! Policy engine scaffolding (Step 1).
//!
//! Holds the denylist rule catalogs (shell / SQL), the secret scanner, and
//! the per-tenant budget wiring. Rule *evaluation* is deliberately not
//! implemented yet — [`PolicyEngine::evaluate`] is an honest
//! `unimplemented!()` until Step 2 lands the matching logic (STEPS.md).

use std::sync::Arc;

use serde::Serialize;
use serde_json::{json, Value};

use crate::budget::{BudgetTracker, DEFAULT_TENANT};
use crate::redact::{RedactionReport, SecretScanner};

/// One denylist rule.
#[derive(Debug, Clone, Serialize)]
pub struct DenyRule {
    /// Stable rule id, e.g. `"shell-rm-rf"`.
    pub id: &'static str,
    /// Human-readable description.
    pub description: &'static str,
    /// Placeholder regex source; compiled and enforced in Step 2.
    pub pattern: &'static str,
}

/// Denylist rule catalogs (shell + SQL).
#[derive(Debug, Clone)]
pub struct Denylist {
    /// Shell command denylist.
    pub shell: Vec<DenyRule>,
    /// SQL statement denylist.
    pub sql: Vec<DenyRule>,
}

impl Denylist {
    /// Step 1 placeholder catalogs. Step 2 compiles each `pattern` with
    /// `regex` and enforces matches inside `evaluate`.
    fn placeholder() -> Self {
        Self {
            shell: vec![
                DenyRule {
                    id: "shell-rm-rf",
                    description: "Recursive force delete",
                    pattern: r"rm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+\S+",
                },
                DenyRule {
                    id: "shell-curl-pipe-sh",
                    description: "Remote script piped into a shell",
                    pattern: r"curl\s+\S+\s*\|\s*(ba|z)?sh",
                },
            ],
            sql: vec![
                DenyRule {
                    id: "sql-drop-table",
                    description: "DROP TABLE statement",
                    pattern: r"(?i)DROP\s+TABLE",
                },
                DenyRule {
                    id: "sql-delete-unbounded",
                    description: "DELETE without a WHERE clause",
                    pattern: r"(?i)DELETE\s+FROM\s+\S+\s*;",
                },
            ],
        }
    }
}

/// Input to [`PolicyEngine::evaluate`]; constructed once Step 2 wires the
/// matching logic.
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize)]
pub struct PolicyRequest {
    /// Tenant making the call.
    pub tenant: String,
    /// MCP tool name, when the call is a tool invocation.
    pub tool_name: Option<String>,
    /// Payload text to inspect.
    pub payload: String,
}

/// Outcome of policy evaluation (filled in by Step 2).
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize)]
pub struct PolicyDecision {
    /// Whether the request may proceed upstream.
    pub allow: bool,
    /// Human-readable reasons supporting the decision.
    pub reasons: Vec<String>,
}

/// Policy engine: secret redaction + denylist catalogs + per-tenant budget
/// wiring.
#[derive(Debug)]
pub struct PolicyEngine {
    scanner: SecretScanner,
    denylist: Denylist,
    budget: Arc<BudgetTracker>,
}

impl PolicyEngine {
    /// Build the engine with placeholder rules and a shared budget tracker.
    pub fn new(budget: Arc<BudgetTracker>) -> Self {
        Self {
            scanner: SecretScanner::new(),
            denylist: Denylist::placeholder(),
            budget,
        }
    }

    /// Shared per-tenant budget tracker.
    pub fn budget(&self) -> &Arc<BudgetTracker> {
        &self.budget
    }

    /// Run the secret scanner over `payload` (placeholder patterns for now).
    pub fn redact(&self, payload: &str) -> RedactionReport {
        self.scanner.scan(payload)
    }

    /// Introspection served by `GET /v1/policies`.
    ///
    /// Reports exactly what is wired today; it does not claim enforcement
    /// that arrives in Step 2.
    pub fn describe(&self) -> Value {
        json!({
            "step": "1-scaffold",
            "redaction": {
                "scanner_patterns": self.scanner.pattern_count(),
                "note": "placeholder patterns; entropy scoring lands in Step 2",
            },
            "denylist": {
                "shell_rules": self.denylist.shell,
                "sql_rules": self.denylist.sql,
                "note": "rule catalogs loaded; evaluate() lands in Step 2",
            },
            "budget": {
                "limit_microcents": self.budget.limit_microcents(),
                "default_tenant": DEFAULT_TENANT,
                "default_tenant_consumed_microcents": self
                    .budget
                    .consumed_microcents(DEFAULT_TENANT),
                "note": "in-memory tracker active; durable backend swaps in later",
            },
        })
    }

    /// Evaluate a request against the denylist rules.
    ///
    /// Deliberately not implemented: rule matching (regex compile, first
    /// match, budget gate) lands in Step 2 per STEPS.md. Callers must not
    /// wire this until then.
    #[allow(dead_code)]
    pub fn evaluate(&self, _request: &PolicyRequest) -> PolicyDecision {
        unimplemented!("denylist evaluation lands in Step 2 (STEPS.md)")
    }
}
