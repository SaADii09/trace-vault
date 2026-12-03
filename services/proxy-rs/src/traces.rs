//! Trace persistence scaffolding (Step 1).
//!
//! [`TraceStore`] is the swap point between the in-memory default (tests,
//! mock mode) and the SQLite/Neon-backed store that lands in Step 3
//! (STEPS.md).

use std::collections::BTreeMap;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One recorded proxy interaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceRecord {
    /// Unique trace id.
    pub id: Uuid,
    /// Wall-clock creation time (UTC).
    pub created_at: DateTime<Utc>,
    /// Tenant that issued the request.
    pub tenant: String,
    /// Interaction kind, e.g. `"chat.completions"` or `"mcp.intercept"`.
    pub kind: String,
    /// Short human-readable summary.
    pub summary: String,
}

/// Filter for [`TraceStore::query`].
#[derive(Debug, Clone, Default)]
pub struct TraceQuery {
    /// Restrict to one tenant; `None` matches all tenants.
    pub tenant: Option<String>,
    /// Maximum number of records returned, newest first.
    pub limit: usize,
}

/// Storage abstraction for traces.
pub trait TraceStore: Send + Sync {
    /// Persist one record.
    fn record(&self, record: TraceRecord);

    /// Query records, newest first.
    fn query(&self, query: &TraceQuery) -> Vec<TraceRecord>;
}

/// Thread-safe in-memory store (default for tests and mock mode).
#[derive(Debug, Default)]
pub struct InMemoryTraceStore {
    records: Mutex<BTreeMap<Uuid, TraceRecord>>,
}

impl InMemoryTraceStore {
    /// Build an empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl TraceStore for InMemoryTraceStore {
    fn record(&self, record: TraceRecord) {
        let mut records = self.records.lock().expect("trace store mutex poisoned");
        records.insert(record.id, record);
    }

    fn query(&self, query: &TraceQuery) -> Vec<TraceRecord> {
        let records = self.records.lock().expect("trace store mutex poisoned");
        let mut selected: Vec<TraceRecord> = records
            .values()
            .filter(|record| match &query.tenant {
                Some(tenant) => &record.tenant == tenant,
                None => true,
            })
            .cloned()
            .collect();
        selected.sort_by_key(|record| std::cmp::Reverse(record.created_at));
        selected.truncate(query.limit);
        selected
    }
}

/// SQLite/Neon-backed store placeholder — wired in Step 3 behind
/// `DATABASE_URL`. Bodies are honest `unimplemented!()` stubs; the type
/// stays compiled so the Step 3 signature cannot silently drift.
#[allow(dead_code)]
#[derive(Debug)]
pub struct SQLiteTraceStore {
    /// SQLite connection string (e.g. `sqlite://traces.db`); consumed by
    /// the `sqlx` pool that Step 3 opens here.
    connection_url: String,
}

#[allow(dead_code)]
impl SQLiteTraceStore {
    /// Construct from a connection string (no connection opened yet).
    pub fn new(connection_url: impl Into<String>) -> Self {
        Self {
            connection_url: connection_url.into(),
        }
    }

    /// Connection string this store was built with.
    pub fn connection_url(&self) -> &str {
        &self.connection_url
    }
}

impl TraceStore for SQLiteTraceStore {
    fn record(&self, _record: TraceRecord) {
        unimplemented!("SQLite trace persistence lands in Step 3 (STEPS.md)")
    }

    fn query(&self, _query: &TraceQuery) -> Vec<TraceRecord> {
        unimplemented!("SQLite trace persistence lands in Step 3 (STEPS.md)")
    }
}
