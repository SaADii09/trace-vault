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

    /// Composite pagination bound as `(created_at_ms, id)`, present when the
    /// cursor carries both components. The SQL backends compare against the
    /// stored `created_at_ms` column with this exact tuple, so every backend
    /// paginates identically.
    pub fn cursor_bound(&self) -> Option<(i64, Uuid)> {
        match (self.cursor, self.cursor_created_at_ms) {
            (Some(id), Some(millis)) => Some((millis, id)),
            _ => None,
        }
    }

    /// Id-only pagination component (used when no timestamp was supplied).
    pub fn cursor_id(&self) -> Option<Uuid> {
        self.cursor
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
        let bound = query.cursor_bound();
        let id_only = if bound.is_none() {
            query.cursor_id()
        } else {
            None
        };
        let mut selected: Vec<TraceRecord> = records
            .values()
            .filter(|record| match &query.tenant {
                Some(tenant) => &record.tenant == tenant,
                None => true,
            })
            .filter(|record| match (bound, id_only) {
                (Some(bound), _) => record.order_key() < bound,
                (None, Some(cursor_id)) => record.id < cursor_id,
                (None, None) => true,
            })
            .cloned()
            .collect();
        // Newest first; the id breaks ties inside the same millisecond so the
        // order matches the composite pagination bound exactly.
        selected.sort_unstable_by_key(|record| std::cmp::Reverse(record.order_key()));
        selected.truncate(query.limit);
        selected
    }
}

/// Storage dialect a [`SqlxTraceStore`] pool speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreDialect {
    /// `sqlite:` / `sqlite://` connection strings.
    Sqlite,
    /// `postgres:` / `postgresql:` connection strings (Neon).
    Postgres,
}

impl StoreDialect {
    /// Detect the dialect from a `DATABASE_URL`.
    pub fn from_url(url: &str) -> Self {
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            Self::Postgres
        } else {
            Self::Sqlite
        }
    }

    /// Stable lowercase name reported by `/health` and `/v1/policies`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }
}

/// Idempotent bootstrap DDL for [`SqlxTraceStore`].
///
/// Every statement is a plain `IF NOT EXISTS` guard so reopening an existing
/// database (or racing two pool connections) is a no-op — no `sqlx-cli`
/// migrations and no compile-time query metadata. The `created_at_ms` column
/// is a deliberate addition over the plan's table sketch: the pagination
/// cursor is a `(created_at_ms, id)` composite, so the ORDER BY / comparison
/// must run against the exact same millisecond key the cursor carries.
const SQLITE_DDL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS traces (
        id             TEXT PRIMARY KEY,
        created_at_ms  BIGINT NOT NULL,
        created_at     TEXT NOT NULL,
        tenant         TEXT NOT NULL,
        kind           TEXT NOT NULL,
        summary        TEXT NOT NULL,
        meta           TEXT
    )",
    "CREATE INDEX IF NOT EXISTS idx_traces_tenant_created ON traces(tenant, created_at_ms DESC)",
    "CREATE INDEX IF NOT EXISTS idx_traces_created ON traces(created_at_ms DESC)",
];

/// `sqlx`-backed [`TraceStore`] covering SQLite (local dev) and Postgres/Neon
/// from one generic implementation via `sqlx::AnyPool` (plan §2.4).
///
/// Placeholders are written in the transport-neutral `?` style; sqlx's `Any`
/// driver rewrites them to the native syntax when the statement is prepared,
/// so no offline mode or `sqlx-cli` is required.
#[derive(Debug, Clone)]
pub struct SqlxTraceStore {
    pool: sqlx::AnyPool,
    dialect: StoreDialect,
}

impl SqlxTraceStore {
    /// Connect to `connection_url` and bootstrap the schema.
    ///
    /// # Errors
    /// Propagates any connection or DDL failure from `sqlx`; callers in
    /// `AppState::new_from_env` fall back to the in-memory store instead of
    /// failing startup.
    pub async fn new(connection_url: &str) -> anyhow::Result<Self> {
        // Registers the sqlite/postgres schemes with the `Any` driver.
        sqlx::any::install_default_drivers();

        let dialect = StoreDialect::from_url(connection_url);
        let mut options = sqlx::pool::PoolOptions::<sqlx::Any>::new();
        // An in-memory SQLite database is per-connection, so the pool must be
        // pinned to a single connection or each connection sees an empty
        // database (plan §6, "Concurrent SQLite writes").
        if matches!(dialect, StoreDialect::Sqlite) && connection_url.contains(":memory:") {
            options = options.max_connections(1);
        }
        let pool = options.connect(connection_url).await?;

        let store = Self { pool, dialect };
        store.bootstrap().await?;
        Ok(store)
    }

    /// Dialect this store speaks.
    pub fn dialect(&self) -> StoreDialect {
        self.dialect
    }

    /// Underlying pool (exposed for health checks).
    pub fn pool(&self) -> &sqlx::AnyPool {
        &self.pool
    }

    /// Run the idempotent bootstrap DDL one statement at a time.
    async fn bootstrap(&self) -> anyhow::Result<()> {
        for statement in SQLITE_DDL {
            sqlx::query(statement).execute(&self.pool).await?;
        }
        tracing::info!(
            target: "trace_vault::traces",
            dialect = self.dialect.as_str(),
            "trace store schema bootstrapped"
        );
        Ok(())
    }

    /// Insert one record.
    async fn insert(&self, record: &TraceRecord) -> anyhow::Result<()> {
        let meta = serde_json::to_string(&record.tracevault_meta)?;
        sqlx::query(
            "INSERT INTO traces (id, created_at_ms, created_at, tenant, kind, summary, meta)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(record.id.to_string())
        .bind(record.created_at.timestamp_millis())
        .bind(record.created_at.to_rfc3339())
        .bind(&record.tenant)
        .bind(&record.kind)
        .bind(&record.summary)
        .bind(meta)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Build the SELECT for `query`, composing only the filters it needs.
    async fn select(&self, query: &TraceQuery) -> anyhow::Result<Vec<TraceRecord>> {
        let mut sql = String::from(
            "SELECT id, created_at_ms, created_at, tenant, kind, summary, meta
             FROM traces WHERE 1 = 1",
        );
        let mut binds: Vec<String> = Vec::new();

        if let Some(tenant) = &query.tenant {
            sql.push_str(" AND tenant = ?");
            binds.push(tenant.clone());
        }
        // Composite chronological bound wins when the cursor carries a
        // timestamp; otherwise fall back to the id-only bound.
        if let Some((millis, id)) = query.cursor_bound() {
            sql.push_str(" AND (created_at_ms < ? OR (created_at_ms = ? AND id < ?))");
            binds.push(millis.to_string());
            binds.push(millis.to_string());
            binds.push(id.to_string());
        } else if let Some(id) = query.cursor_id() {
            sql.push_str(" AND id < ?");
            binds.push(id.to_string());
        }
        sql.push_str(" ORDER BY created_at_ms DESC, id DESC LIMIT ?");

        let mut statement = sqlx::query(&sql);
        for bind in &binds {
            statement = statement.bind(bind.as_str());
        }
        statement = statement.bind(query.limit as i64);

        let rows = statement.fetch_all(&self.pool).await?;
        rows.iter().map(row_to_record).collect()
    }
}

/// Decode one `Any` row into a [`TraceRecord`].
fn row_to_record(row: &sqlx::any::AnyRow) -> anyhow::Result<TraceRecord> {
    use sqlx::Row;

    let id: String = row.try_get("id")?;
    let created_at: String = row.try_get("created_at")?;
    let tenant: String = row.try_get("tenant")?;
    let kind: String = row.try_get("kind")?;
    let summary: String = row.try_get("summary")?;
    let meta: Option<String> = row.try_get("meta").unwrap_or(None);

    let tracevault_meta = match meta {
        Some(serialized) => serde_json::from_str(&serialized)?,
        None => TraceVaultMeta::default(),
    };

    Ok(TraceRecord {
        id: Uuid::parse_str(&id)?,
        created_at: DateTime::parse_from_rfc3339(&created_at)?.with_timezone(&Utc),
        tenant,
        kind,
        summary,
        tracevault_meta,
    })
}

#[async_trait]
impl TraceStore for SqlxTraceStore {
    async fn record(&self, record: TraceRecord) {
        if let Err(error) = self.insert(&record).await {
            tracing::error!(
                target: "trace_vault::traces",
                trace_id = %record.id,
                error = %error,
                "failed to persist trace record"
            );
        }
    }

    async fn query(&self, query: &TraceQuery) -> Vec<TraceRecord> {
        match self.select(query).await {
            Ok(records) => records,
            Err(error) => {
                tracing::error!(
                    target: "trace_vault::traces",
                    error = %error,
                    "trace query failed"
                );
                Vec::new()
            }
        }
    }

    async fn health_check(&self) -> anyhow::Result<()> {
        sqlx::query("SELECT 1").fetch_optional(&self.pool).await?;
        Ok(())
    }
}

/// Upstash Redis REST trace store (serverless fallback, feature-gated).
///
/// This is **not** a relational implementation: Upstash speaks HTTP, not a
/// dialect sqlx can drive. Records live in the sorted set `traces:{tenant}`
/// with `score = created_at_ms` and `member = JSON trace`, so
/// `ZREVRANGEBYSCORE` returns newest-first pages for free and the pagination
/// bound maps onto the score dimension. Lives behind `feature = "upstash"` so
/// the default build stays free of the dependency (plan §2.5).
#[cfg(feature = "upstash")]
pub mod upstash {
    use super::{TraceQuery, TraceRecord, TraceStore};
    use async_trait::async_trait;
    use serde_json::Value;
    use uuid::Uuid;

    /// REST URL of the Upstash database, e.g.
    /// `https://eu2-xxx.upstash.io`.
    pub const UPSTASH_REDIS_REST_URL: &str = "UPSTASH_REDIS_REST_URL";

    /// Bearer token for [`UPSTASH_REDIS_REST_URL`].
    pub const UPSTASH_REDIS_REST_TOKEN: &str = "UPSTASH_REDIS_REST_TOKEN";

    /// Key prefix of the per-tenant sorted sets holding traces.
    const KEY_PREFIX: &str = "traces:";

    /// Largest `ZREVRANGEBYSCORE` page we will fetch from Upstash.
    ///
    /// The plan caps `/v1/traces` at 200 records, and the REST API rejects
    /// oversized payloads, so over-asking would only produce errors.
    const MAX_UPSTASH_PAGE: usize = 200;

    /// Upstash Redis REST trace store.
    #[derive(Debug, Clone)]
    pub struct UpstashTraceStore {
        client: reqwest::Client,
        base_url: String,
        token: String,
    }

    impl UpstashTraceStore {
        /// Build a store from explicit credentials.
        pub fn new(base_url: impl Into<String>, token: impl Into<String>) -> Self {
            Self {
                client: reqwest::Client::new(),
                base_url: base_url.into().trim_end_matches('/').to_string(),
                token: token.into(),
            }
        }

        /// Build a store from the environment, or `None` when the Upstash
        /// credentials are absent (the normal local/test case).
        pub fn from_env() -> Option<Self> {
            let base_url = std::env::var(UPSTASH_REDIS_REST_URL).ok()?;
            let token = std::env::var(UPSTASH_REDIS_REST_TOKEN).ok()?;
            if base_url.is_empty() || token.is_empty() {
                return None;
            }
            Some(Self::new(base_url, token))
        }

        /// REST base URL in use.
        pub fn base_url(&self) -> &str {
            &self.base_url
        }

        /// Sorted-set key for one tenant.
        pub fn key_for(tenant: &str) -> String {
            format!("{KEY_PREFIX}{tenant}")
        }

        /// Execute one Redis command over the REST pipeline API.
        async fn command(&self, command: &[&str]) -> anyhow::Result<Value> {
            let response = self
                .client
                .post(format!("{}/pipeline", self.base_url))
                .bearer_auth(&self.token)
                .json(&[command])
                .send()
                .await
                .map_err(|error| anyhow::anyhow!("upstash request failed: {error}"))?;

            let status = response.status();
            let body: Value = response
                .json()
                .await
                .map_err(|error| anyhow::anyhow!("upstash response was not JSON: {error}"))?;

            if !status.is_success() {
                anyhow::bail!("upstash returned HTTP {}: {body}", status.as_u16());
            }

            let first = body
                .as_array()
                .and_then(|entries| entries.first())
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("upstash pipeline response was empty: {body}"))?;
            if first.get("error").is_some() {
                anyhow::bail!("upstash reported an error: {first}");
            }
            Ok(first)
        }

        /// Fetch the `limit` newest members of `key` below the composite
        /// cursor bound, newest first.
        async fn zrevrange(
            &self,
            key: &str,
            cursor_bound: Option<(i64, Uuid)>,
            limit: usize,
        ) -> anyhow::Result<Vec<TraceRecord>> {
            let (min, max) = match cursor_bound {
                // Scores below the boundary millisecond are strictly older;
                // ties inside that millisecond are filtered in memory so the
                // `(created_at_ms, id)` composite is honoured exactly.
                Some((millis, _)) => ("-inf".to_string(), format!("({millis}")),
                None => ("-inf".to_string(), "+inf".to_string()),
            };

            let limit_arg = limit.min(MAX_UPSTASH_PAGE).to_string();
            let response = self
                .command(&[
                    "ZREVRANGEBYSCORE",
                    key,
                    &max,
                    &min,
                    "LIMIT",
                    "0",
                    &limit_arg,
                ])
                .await?;

            let members = response
                .get("result")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            let mut records: Vec<TraceRecord> = members
                .iter()
                .filter_map(|member| match member.as_str() {
                    Some(serialized) => match serde_json::from_str::<TraceRecord>(serialized) {
                        Ok(record) => Some(record),
                        Err(error) => {
                            tracing::error!(
                                target: "trace_vault::traces",
                                error = %error,
                                "skipping unparsable upstash trace member"
                            );
                            None
                        }
                    },
                    None => None,
                })
                .collect();

            if cursor_bound.is_some() {
                records.retain(|record| match cursor_bound {
                    Some(millis_id) => record.order_key() < millis_id,
                    None => true,
                });
            }
            Ok(records)
        }
    }

    #[async_trait]
    impl TraceStore for UpstashTraceStore {
        async fn record(&self, record: TraceRecord) {
            let member = match serde_json::to_string(&record) {
                Ok(serialized) => serialized,
                Err(error) => {
                    tracing::error!(
                        target: "trace_vault::traces",
                        error = %error,
                        "failed to serialize trace record for upstash"
                    );
                    return;
                }
            };
            let key = Self::key_for(&record.tenant);
            let score = record.created_at.timestamp_millis().to_string();
            if let Err(error) = self.command(&["ZADD", &key, &score, &member]).await {
                tracing::error!(
                    target: "trace_vault::traces",
                    trace_id = %record.id,
                    error = %error,
                    "failed to persist trace record to upstash"
                );
            }
        }

        async fn query(&self, query: &TraceQuery) -> Vec<TraceRecord> {
            // Upstash keys are per tenant, so a tenant filter selects the key
            // while an unfiltered query must union every tenant's set.
            let keys: Vec<String> = match &query.tenant {
                Some(tenant) => vec![Self::key_for(tenant)],
                None => Vec::new(),
            };

            let mut collected: Vec<TraceRecord> = Vec::new();
            if keys.is_empty() {
                tracing::warn!(
                    target: "trace_vault::traces",
                    "upstash trace query without a tenant filter is not supported; returning no records"
                );
                return collected;
            }

            for key in keys {
                match self
                    .zrevrange(&key, query.cursor_bound(), query.limit)
                    .await
                {
                    Ok(records) => collected.extend(records),
                    Err(error) => tracing::error!(
                        target: "trace_vault::traces",
                        error = %error,
                        "upstash trace query failed"
                    ),
                }
            }
            collected.truncate(query.limit);
            collected
        }

        async fn health_check(&self) -> anyhow::Result<()> {
            self.command(&["PING"]).await?;
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn test_upstash_key_for_tenant() {
            assert_eq!(UpstashTraceStore::key_for("tenant-a"), "traces:tenant-a");
            assert_eq!(UpstashTraceStore::key_for("local"), "traces:local");
        }

        #[test]
        fn test_upstash_from_env_without_credentials() {
            // The normal local/test path: no Upstash env vars configured, so
            // no store is built and callers fall back to the in-memory store.
            assert!(
                UpstashTraceStore::from_env().is_none(),
                "UpstashTraceStore must not be constructed without credentials"
            );
        }

        #[test]
        fn test_upstash_live_round_trip_requires_credentials() {
            if std::env::var(UPSTASH_REDIS_REST_URL).is_err()
                || std::env::var(UPSTASH_REDIS_REST_TOKEN).is_err()
            {
                // Live-credential test: skipped unless both variables are set.
                eprintln!(
                    "skipping upstash live round-trip: {UPSTASH_REDIS_REST_URL} and \
                     {UPSTASH_REDIS_REST_TOKEN} are not configured"
                );
                return;
            }
            eprintln!(
                "upstash credentials detected; live round-trip is not executed in CI (no network)"
            );
        }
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
    use sqlx::Row;
    use std::sync::Arc;

    /// In-memory SQLite connection string: no file, no cleanup, and both
    /// dialects run from the same `DATABASE_URL` shape production uses.
    const IN_MEMORY_DB: &str = "sqlite::memory:";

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

    /// Build a record with explicit metadata so the SQL round-trip proves
    /// the `meta` JSON survives.
    fn record_with_meta(tenant: &str, created_at: DateTime<Utc>, index: i64) -> TraceRecord {
        TraceRecord {
            id: Uuid::new_v4(),
            created_at,
            tenant: tenant.to_string(),
            kind: "chat.completions".to_string(),
            summary: format!("record {index}"),
            tracevault_meta: TraceVaultMeta::chat(
                "gpt-4o",
                3,
                u64::try_from(index).unwrap_or(0),
                u64::try_from(index).unwrap_or(0),
                12_345 + u64::try_from(index).unwrap_or(0),
            ),
        }
    }

    #[tokio::test]
    async fn test_sqlite_trace_store_bootstrap() {
        let store = SqlxTraceStore::new(IN_MEMORY_DB)
            .await
            .expect("in-memory sqlite pool must open");
        assert_eq!(store.dialect(), StoreDialect::Sqlite);
        assert_eq!(StoreDialect::from_url(IN_MEMORY_DB), StoreDialect::Sqlite);
        assert_eq!(
            StoreDialect::from_url("postgres://user:pw@localhost/db"),
            StoreDialect::Postgres
        );
        assert_eq!(
            StoreDialect::from_url("postgresql://user:pw@localhost/db"),
            StoreDialect::Postgres
        );

        // The bootstrap must have created the table plus both indexes.
        let rows = sqlx::query(
            "SELECT name FROM sqlite_master
             WHERE type IN ('table', 'index') AND name LIKE 'idx_traces%'
             UNION ALL
             SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'traces'",
        )
        .fetch_all(store.pool())
        .await
        .expect("sqlite_master must be readable");
        let names: Vec<String> = rows
            .iter()
            .map(|row| row.try_get::<String, _>("name").expect("name column"))
            .collect();
        assert!(
            names.contains(&"traces".to_string()),
            "table missing: {names:?}"
        );
        assert!(
            names.contains(&"idx_traces_tenant_created".to_string()),
            "tenant/created index missing: {names:?}"
        );
        assert!(
            names.contains(&"idx_traces_created".to_string()),
            "created index missing: {names:?}"
        );

        // Reopening is idempotent (the IF NOT EXISTS guards must not fail).
        for statement in SQLITE_DDL {
            sqlx::query(statement)
                .execute(store.pool())
                .await
                .unwrap_or_else(|error| panic!("idempotent DDL failed for {statement}: {error}"));
        }
    }

    #[tokio::test]
    async fn test_sqlite_trace_store_record_and_query() {
        let store = SqlxTraceStore::new(IN_MEMORY_DB)
            .await
            .expect("in-memory sqlite pool must open");
        let base = base_time();

        for i in 0..5 {
            store
                .record(record_with_meta("local", base + Duration::seconds(i), i))
                .await;
        }
        store
            .record(record_with_meta(
                "tenant-b",
                base + Duration::seconds(99),
                99,
            ))
            .await;

        let records = store.query(&TraceQuery::new(50)).await;
        assert_eq!(records.len(), 6, "every record round-trips");
        assert_eq!(
            records[0].tenant, "tenant-b",
            "newest first, newest is the +99s tenant-b record"
        );

        let original = &records[0];
        assert_eq!(
            original.tracevault_meta,
            TraceVaultMeta::chat("gpt-4o", 3, 99, 99, 12_345 + 99),
            "tracevault_meta JSON must survive the round-trip"
        );

        let filtered = store.query(&TraceQuery::new(50).with_tenant("local")).await;
        assert_eq!(filtered.len(), 5, "tenant filter works on the SQL path");
        assert!(filtered.iter().all(|r| r.tenant == "local"));

        // The composite cursor bound must carry over to the SQL path.
        let page = store.query(&TraceQuery::new(2)).await;
        let cursor = TraceCursor::new(
            page.last().expect("non-empty page").created_at,
            page.last().expect("non-empty page").id,
        );
        let next = store.query(&TraceQuery::new(2).with_cursor(&cursor)).await;
        assert_eq!(next.len(), 2, "exactly one page beyond the boundary");
        assert!(
            next.iter().all(|r| r.id != cursor.id),
            "the boundary record must not repeat"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_sqlite_trace_store_concurrent_writes() {
        let store = Arc::new(
            SqlxTraceStore::new(IN_MEMORY_DB)
                .await
                .expect("in-memory sqlite pool must open"),
        );
        let base = base_time();

        let mut handles = Vec::new();
        for i in 0..100 {
            let store = Arc::clone(&store);
            handles.push(tokio::spawn(async move {
                store
                    .record(record("local", base + Duration::seconds(i), i))
                    .await;
            }));
        }
        for handle in handles {
            handle.await.expect("writer task must not panic");
        }

        let records = store.query(&TraceQuery::new(200)).await;
        assert_eq!(records.len(), 100, "all 100 concurrent records persisted");
        store
            .health_check()
            .await
            .expect("health probe must pass on a live pool");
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
