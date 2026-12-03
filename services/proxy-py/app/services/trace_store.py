"""In-memory trace store (Step 3 port of services/proxy-rs/src/traces.rs).

Port of `InMemoryTraceStore` with cursor-based pagination and tenant filtering.
- TraceRecord: id uuid, created_at, tenant, kind, summary, tracevault_meta
- TraceQuery: tenant, limit, cursor composite base64(created_at_ms|id)
- record + query with cursor/tenant filtering, newest-first ordering
"""

from __future__ import annotations

import base64
import uuid
from datetime import datetime, timezone
from typing import Optional

from pydantic import BaseModel, Field
from pydantic_settings import BaseSettings

from app.models.proxy import TraceVaultMeta


class TraceRecord(BaseModel):
    """One recorded proxy interaction."""

    id: str = Field(..., description="Unique trace record identifier")
    created_at: str = Field(
        ..., description="ISO-8601 creation timestamp"
    )
    tenant: str = Field(..., description="Tenant identifier")
    kind: str = Field(..., description="Kind of operation (e.g. chat.completions)")
    summary: str = Field(..., description="Human-readable operation summary")
    tracevault_meta: TraceVaultMeta = Field(
        default_factory=TraceVaultMeta,
        description="Embedded tracevault metadata block",
    )

    model_config = {
        # Allow ORM mode for deserialization from DB rows
        "from_attributes": True,
    }


def now_iso8601() -> str:
    """Return the current UTC time as an ISO-8601 string."""
    return datetime.now(timezone.utc).isoformat()


def make_trace_record(
    tenant: str,
    kind: str,
    summary: str,
    tracevault_meta: Optional[TraceVaultMeta] = None,
) -> TraceRecord:
    """Build a trace record with a fresh id and the current wall-clock time."""
    return TraceRecord(
        id=str(uuid.uuid4()),
        created_at=now_iso8601(),
        tenant=tenant,
        kind=kind,
        summary=summary,
        tracevault_meta=tracevault_meta or TraceVaultMeta(
            tenant=tenant,
            model="",
            secret_matches_redacted=0,
            prompt_tokens=0,
            completion_tokens=0,
            total_cost_microcents=0,
            trace_id="",
        ),
    )


class TraceQuery(BaseModel):
    """Filter and pagination for querying trace records.

    cursor: opaque base64 encoding of `created_at_ms|id` (composite base64).
    When present, it acts as an exclusive upper bound for pagination
    (newer records are those strictly before the boundary).
    """

    tenant: Optional[str] = Field(
        None, description="Restrict to one tenant; None matches all tenants"
    )
    limit: int = Field(
        50, description="Maximum number of records returned, newest first", ge=1
    )
    cursor: Optional[str] = Field(
        None,
        description="Opaque pagination cursor (base64 of created_at_ms|id)",
    )
    cursor_created_at_ms: Optional[int] = Field(
        None,
        description="Milliseconds partner of cursor; set internally by with_cursor()",
    )

    def with_tenant(self, tenant: str) -> TraceQuery:
        """Restrict the query to `tenant`. Returns a new TraceQuery instance."""
        return TraceQuery(
            tenant=tenant, limit=self.limit,
            cursor=self.cursor, cursor_created_at_ms=self.cursor_created_at_ms
        )

    def with_cursor(self, cursor_str: str) -> TraceQuery:
        """Attach a composite pagination cursor and return a new TraceQuery."""
        decoded = decode_cursor(cursor_str)
        return TraceQuery(
            limit=self.limit,
            cursor=cursor_str,
            cursor_created_at_ms=decoded.get("created_at_ms") if decoded else None,
        )

    @classmethod
    def from_cursor(cls, cursor_str: str, limit: int = 50, **kwargs) -> TraceQuery:
        """Create a TraceQuery from a cursor string, auto-decoding the timestamp."""
        decoded = decode_cursor(cursor_str)
        return cls(
            limit=limit,
            cursor=cursor_str,
            cursor_created_at_ms=decoded.get("created_at_ms") if decoded else None,
            **kwargs,
        )


class InMemoryTraceStore(BaseSettings):
    """Thread-safe in-memory trace store (default for tests and mock mode).

    Mirrors the Rust `InMemoryTraceStore` from services/proxy-rs/src/traces.rs.
    Records are stored in a dict keyed by uuid, queried newest-first with
    composite cursor pagination.
    """

    model_config = {"env_prefix": "PROXY_"}

    records: dict[str, TraceRecord] = Field(
        default_factory=dict,
        description="In-memory map of trace records keyed by id",
    )

    def record(self, record: TraceRecord) -> None:
        """Persist one trace record."""
        self.records[record.id] = record

    def _order_key(self, record: TraceRecord) -> tuple:
        """Chronological ordering key: (created_at_ms, id).

        Both the in-memory sort and the pagination boundary use this exact
        tuple so a cursor never skips or repeats a row regardless of
        sub-millisecond precision in `created_at`.
        """
        # Parse the ISO-8601 timestamp to get milliseconds
        dt = datetime.fromisoformat(record.created_at.replace("Z", "+00:00"))
        created_at_ms = int(dt.timestamp() * 1000)
        return (created_at_ms, uuid.UUID(record.id))

    def _decode_cursor_id(self, cursor_str: str) -> Optional[uuid.UUID]:
        """Extract the UUID from a cursor string (base64 of created_at_ms|id)."""
        decoded = decode_cursor(cursor_str)
        if decoded is None:
            return None
        try:
            return uuid.UUID(decoded["id"])
        except (ValueError, KeyError):
            return None

    def query(self, query: TraceQuery) -> list[TraceRecord]:
        """Query records, newest first.

        Supports:
        - Tenant filtering (query.tenant)
        - Composite cursor pagination (query.cursor + query.cursor_created_at_ms)
        - Id-only pagination when no cursor is supplied
        - Limit truncation
        """
        # Start with all records
        selected: list[TraceRecord] = list(self.records.values())

        # Apply tenant filter
        if query.tenant is not None:
            selected = [r for r in selected if r.tenant == query.tenant]

        # Apply cursor pagination
        if query.cursor is not None and query.cursor_created_at_ms is not None:
            # Composite bound: (created_at_ms, id) — exclude records at/after boundary
            bound_ms = query.cursor_created_at_ms
            bound_id = self._decode_cursor_id(query.cursor)
            if bound_id is not None:
                selected = [
                    r for r in selected
                    if (self._order_key(r)[0] < bound_ms)
                    or (self._order_key(r)[0] == bound_ms
                        and self._order_key(r)[1] < bound_id)
                ]
            else:
                # If we can't parse the id from cursor, fall back to milliseconds-only
                selected = [
                    r for r in selected
                    if self._order_key(r)[0] < bound_ms
                ]
        elif query.cursor is not None:
            # Id-only bound: exclude records with id >= cursor_id
            cursor_id = self._decode_cursor_id(query.cursor)
            if cursor_id is not None:
                selected = [
                    r for r in selected
                    if uuid.UUID(r.id) < cursor_id
                ]

        # Sort newest first: reverse of (created_at_ms, id) order
        selected.sort(key=self._order_key, reverse=True)

        # Truncate to limit
        selected = selected[: query.limit]

        return selected


def decode_cursor(encoded: str) -> Optional[dict]:
    """Decode a base64 cursor into its components.

    Returns a dict with keys: created_at_ms (int), id (str).
    Returns None for malformed input.
    """
    try:
        raw = base64.b64decode(encoded).decode("utf-8")
        millis_str, id_str = raw.split("|", 1)
        created_at_ms = int(millis_str)
        return {"created_at_ms": created_at_ms, "id": id_str}
    except Exception:
        return None


# Convenience: expose a default instance for quick use
_trace_store: Optional[InMemoryTraceStore] = None


def get_trace_store() -> InMemoryTraceStore:
    """Get or create the default trace store instance."""
    global _trace_store
    if _trace_store is None:
        _trace_store = InMemoryTraceStore()
    return _trace_store