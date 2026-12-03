//! Trace persistence (Step 3).
//!
//! [`TraceStore`] is the swap point between three backends: the in-memory
//! default (tests, mock mode), the `sqlx`-backed SQLite/Neon store, and the
//! optional Upstash REST store. Queries paginate newest-first with a
//! *composite* cursor: a UUID v4 is random, so ordering on `id` alone is
//! not chronological — the cursor carries both the `created_at` of the
//! boundary record and its `id`, encoded on the wire as base64
//! `created_at_ms|id` (see `docs/superpowers/plans/2026-12-03-step3-trace-vault.md`
//! §6).

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Base64 alphabet for the opaque pagination cursor (standard, padded).
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// TraceVault-specific metadata recorded alongside a [`TraceRecord`].
///
/// Every field carries a `#[serde(default)]` so records written by an older
/// revision (or by the SQLite `meta` column) still deserialize.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceVaultMeta {
    /// Model that served (or would have served) the request.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// Secret matches redacted out of the request payload.
    #[serde(default)]
    pub secret_matches_redacted: u64,
    /// Prompt tokens charged pre-flight.
    #[serde(default)]
    pub prompt_tokens: u64,
    /// Completion tokens reconciled post-flight.
    #[serde(default)]
    pub completion_tokens: u64,
    /// Total micro-cents charged for the request (integer, never floats).
    #[serde(default)]
    pub total_cost_microcents: u64,
    /// Micro-cents the post-flight reconciliation could not charge because
    /// the tenant ceiling was already reached. The response is never failed
    /// over this — it is recorded for the operator to see.
    #[serde(default)]
    pub budget_overage_microcents: u64,
}

impl TraceVaultMeta {
    /// Metadata for a chat completion that went through budget accounting.
    pub fn chat(
        model: &str,
        secret_matches_redacted: usize,
        prompt_tokens: u64,
        completion_tokens: u64,
        total_cost_microcents: u64,
    ) -> Self {
        Self {
            model: model.to_string(),
            secret_matches_redacted: secret_matches_redacted as u64,
            prompt_tokens,
            completion_tokens,
            total_cost_microcents,
            budget_overage_microcents: 0,
        }
    }

    /// Attach an uncharged micro-cent overage (builder-style).
    pub fn with_budget_overage_microcents(mut self, microcents: u64) -> Self {
        self.budget_overage_microcents = microcents;
        self
    }
}

/// One recorded proxy interaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// TraceVault metadata (tokens, cost, secret matches, budget overage).
    #[serde(default)]
    pub tracevault_meta: TraceVaultMeta,
}

impl TraceRecord {
    /// Build a record with a fresh id and the current wall-clock time.
    pub fn new(
        tenant: impl Into<String>,
        kind: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            created_at: Utc::now(),
            tenant: tenant.into(),
            kind: kind.into(),
            summary: summary.into(),
            tracevault_meta: TraceVaultMeta::default(),
        }
    }

    /// Chronological ordering key: creation milliseconds then id.
    ///
    /// Both the in-memory sort and the pagination boundary use this exact
    /// tuple so a cursor never skips or repeats a row regardless of
    /// sub-millisecond precision in `created_at`.
    pub fn order_key(&self) -> (i64, Uuid) {
        (self.created_at.timestamp_millis(), self.id)
    }
}

/// Opaque pagination cursor: base64 of `created_at_ms|id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceCursor {
    /// Creation time of the boundary record.
    pub created_at: DateTime<Utc>,
    /// Id of the boundary record.
    pub id: Uuid,
}

impl TraceCursor {
    /// Build a cursor from the boundary record.
    pub fn new(created_at: DateTime<Utc>, id: Uuid) -> Self {
        Self { created_at, id }
    }

    /// Encode as an opaque base64 string safe for a URL query parameter.
    pub fn encode(&self) -> String {
        let raw = format!("{}|{}", self.created_at.timestamp_millis(), self.id);
        base64_encode(raw.as_bytes())
    }

    /// Decode an opaque cursor produced by [`TraceCursor::encode`].
    ///
    /// Returns `None` for malformed input (handlers answer `400`).
    pub fn decode(encoded: &str) -> Option<Self> {
        let raw = String::from_utf8(base64_decode(encoded)?).ok()?;
        let (millis, id) = raw.split_once('|')?;
        let created_at = DateTime::<Utc>::from_timestamp_millis(millis.parse().ok()?)?;
        Some(Self {
            created_at,
            id: Uuid::parse_str(id).ok()?,
        })
    }
}

/// Filter for [`TraceStore::query`].
#[derive(Debug, Clone, Default)]
pub struct TraceQuery {
    /// Restrict to one tenant; `None` matches all tenants.
    pub tenant: Option<String>,
    /// Maximum number of records returned, newest first.
    pub limit: usize,
    /// Exclusive upper bound: the id of the last record of the previous page.
    pub cursor: Option<Uuid>,
    /// Milliseconds partner of [`TraceQuery::cursor`]; when present the
    /// bound is the chronological composite `(cursor_created_at_ms, cursor)`.
    pub cursor_created_at_ms: Option<i64>,
}

impl TraceQuery {
    /// Build a query for `limit` records across every tenant.
    pub fn new(limit: usize) -> Self {
        Self {
            tenant: None,
            limit,
            cursor: None,
            cursor_created_at_ms: None,
        }
    }

    /// Restrict the query to `tenant`.
    pub fn with_tenant(mut self, tenant: impl Into<String>) -> Self {
        self.tenant = Some(tenant.into());
        self
    }

    /// Attach a composite pagination cursor.
    pub fn with_cursor(mut self, cursor: &TraceCursor) -> Self {
        self.cursor = Some(cursor.id);
        self.cursor_created_at_ms = Some(cursor.created_at.timestamp_millis());
        self
    }

    /// The resolved exclusive upper bound for this query.
    fn bound(&self) -> CursorBound {
        match (self.cursor, self.cursor_created_at_ms) {
            (Some(id), Some(millis)) => CursorBound::Composite(millis, id),
            (Some(id), None) => CursorBound::IdOnly(id),
            (None, _) => CursorBound::Unbounded,
        }
    }
}

/// Resolved pagination bound of a [`TraceQuery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CursorBound {
    /// No bound: return the newest records.
    Unbounded,
    /// Composite `(created_at_ms, id)` exclusive upper bound (chronological).
    Composite(i64, Uuid),
    /// Id-only exclusive upper bound (fallback when no timestamp is supplied).
    IdOnly(Uuid),
}

/// Whether `record` is strictly older than `bound`.
fn within_bound(record: &TraceRecord, bound: CursorBound) -> bool {
    match bound {
        CursorBound::Unbounded => true,
        CursorBound::Composite(millis, id) => record.order_key() < (millis, id),
        CursorBound::IdOnly(id) => record.id < id,
    }
}

/// Storage abstraction for traces.
#[async_trait]
pub trait TraceStore: Send + Sync {
    /// Persist one record.
    async fn record(&self, record: TraceRecord);

    /// Query records, newest first.
    async fn query(&self, query: &TraceQuery) -> Vec<TraceRecord>;

    /// Liveness / capability probe; the in-memory store always answers `Ok`.
    async fn health_check(&self) -> anyhow::Result<()> {
        Ok(())
    }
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

#[async_trait]
impl TraceStore for InMemoryTraceStore {
    async fn record(&self, record: TraceRecord) {
        let mut records = self.records.lock().expect("trace store mutex poisoned");
        records.insert(record.id, record);
    }

    async fn query(&self, query: &TraceQuery) -> Vec<TraceRecord> {
        let records = self.records.lock().expect("trace store mutex poisoned");
        let bound = query.bound();
        let mut selected: Vec<TraceRecord> = records
            .values()
            .filter(|record| match &query.tenant {
                Some(tenant) => &record.tenant == tenant,
                None => true,
            })
            .filter(|record| within_bound(record, bound))
            .cloned()
            .collect();
        // Newest first; the id breaks ties inside the same millisecond so the
        // order matches the composite pagination bound exactly.
        selected.sort_unstable_by_key(|record| std::cmp::Reverse(record.order_key()));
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

#[async_trait]
impl TraceStore for SQLiteTraceStore {
    async fn record(&self, _record: TraceRecord) {
        unimplemented!("SQLite trace persistence lands in Step 3 (STEPS.md)")
    }

    async fn query(&self, _query: &TraceQuery) -> Vec<TraceRecord> {
        unimplemented!("SQLite trace persistence lands in Step 3 (STEPS.md)")
    }
}

/// Encode standard (padded) base64 without a new dependency.
fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_ALPHABET[(triple >> 18) as usize & 0x3f] as char);
        out.push(BASE64_ALPHABET[(triple >> 12) as usize & 0x3f] as char);
        out.push(if chunk.len() > 1 {
            BASE64_ALPHABET[(triple >> 6) as usize & 0x3f] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_ALPHABET[triple as usize & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

/// Decode standard base64 (padded or unpadded); `None` on invalid input.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut sextets: Vec<u8> = Vec::with_capacity(text.len());
    for byte in text.bytes() {
        let value = match byte {
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        sextets.push(value);
    }
    let mut out = Vec::with_capacity(sextets.len() * 3 / 4);
    for chunk in sextets.chunks(4) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let b3 = *chunk.get(3).unwrap_or(&0) as u32;
        let triple = (b0 << 18) | (b1 << 12) | (b2 << 6) | b3;
        out.push((triple >> 16) as u8);
        if chunk.len() > 2 {
            out.push((triple >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(triple as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    /// Fixed origin so the pagination walk is deterministic.
    fn base_time() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .expect("fixed rfc3339 origin")
            .with_timezone(&Utc)
    }

    fn record(tenant: &str, created_at: DateTime<Utc>, index: i64) -> TraceRecord {
        TraceRecord {
            id: Uuid::new_v4(),
            created_at,
            tenant: tenant.to_string(),
            kind: "chat.completions".to_string(),
            summary: format!("record {index}"),
            tracevault_meta: TraceVaultMeta::default(),
        }
    }

    #[tokio::test]
    async fn test_inmemory_trace_store_cursor_pagination() {
        let store = InMemoryTraceStore::new();
        let base = base_time();
        for i in 0..10 {
            store
                .record(record("local", base + Duration::seconds(i), i))
                .await;
        }

        // Walk the store three records at a time; every page must be
        // newest-first and together the pages must cover all ten records
        // exactly once.
        let mut seen: Vec<Uuid> = Vec::new();
        let mut cursor: Option<TraceCursor> = None;
        let mut pages = 0usize;
        loop {
            let mut query = TraceQuery::new(3);
            if let Some(cursor) = &cursor {
                query = query.with_cursor(cursor);
                assert_eq!(
                    TraceCursor::decode(&cursor.encode()).as_ref(),
                    Some(cursor),
                    "the opaque cursor must round-trip through base64"
                );
            }
            let page = store.query(&query).await;
            if page.is_empty() {
                break;
            }
            pages += 1;
            for record in &page {
                assert!(
                    !seen.contains(&record.id),
                    "record {} returned twice",
                    record.id
                );
                seen.push(record.id);
            }
            for pair in page.windows(2) {
                assert!(
                    pair[0].order_key() > pair[1].order_key(),
                    "each page must be newest-first"
                );
            }
            let boundary = TraceCursor::new(
                page.last().expect("non-empty page").created_at,
                page.last().expect("non-empty page").id,
            );
            if page.len() < 3 {
                break;
            }
            cursor = Some(boundary);
        }

        assert_eq!(seen.len(), 10, "pagination must cover every record");
        assert_eq!(pages, 4, "10 records at a page size of 3 = 3/3/3/1");
    }

    #[tokio::test]
    async fn test_inmemory_trace_store_tenant_filter() {
        let store = InMemoryTraceStore::new();
        let base = base_time();
        for i in 0..3 {
            store
                .record(record("tenant-a", base + Duration::seconds(i), i))
                .await;
            store
                .record(record("tenant-b", base + Duration::seconds(i), i))
                .await;
        }

        let filtered = store
            .query(&TraceQuery::new(50).with_tenant("tenant-a"))
            .await;
        assert_eq!(filtered.len(), 3, "only tenant-a records match");
        assert!(filtered.iter().all(|r| r.tenant == "tenant-a"));

        let all = store.query(&TraceQuery::new(50)).await;
        assert_eq!(all.len(), 6, "no filter matches every tenant");
        assert!(
            all.iter().any(|r| r.tenant == "tenant-a")
                && all.iter().any(|r| r.tenant == "tenant-b"),
            "both tenants are visible without a filter"
        );

        // The cursor bound also applies to a filtered query.
        let page = store
            .query(&TraceQuery::new(2).with_tenant("tenant-a"))
            .await;
        let cursor = TraceCursor::new(
            page.last().expect("non-empty page").created_at,
            page.last().expect("non-empty page").id,
        );
        let next = store
            .query(
                &TraceQuery::new(2)
                    .with_tenant("tenant-a")
                    .with_cursor(&cursor),
            )
            .await;
        assert_eq!(next.len(), 1, "one tenant-a record is left after page one");
        assert!(
            !next.iter().any(|r| r.id == cursor.id),
            "the boundary record must not repeat"
        );
    }
}
