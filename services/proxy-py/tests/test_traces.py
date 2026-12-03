"""Real tests for C8: InMemoryTraceStore — record, query, cursor pagination, tenant filter, meta round-trip.

Mirrors the Rust test suite in services/proxy-rs/src/traces.rs:
- test_inmemory_trace_store_cursor_pagination
- test_inmemory_trace_store_tenant_filter
- test_inmemory_trace_store_record_and_query (round-trip)
"""

import base64
import uuid
import pytest
from datetime import datetime, timezone

from app.services.trace_store import (
    InMemoryTraceStore,
    TraceRecord,
    TraceQuery,
    make_trace_record,
    decode_cursor,
    get_trace_store,
)


class TestTraceRecord:
    """TraceRecord shape and basic construction."""

    def test_minimal_fields(self):
        rec = TraceRecord(
            id="trace-abc123",
            created_at="2026-01-01T00:00:00Z",
            tenant="local",
            kind="chat.completions",
            summary="chat completion via mock",
            tracevault_meta={
                "tenant": "local",
                "model": "",
                "secret_matches_redacted": 0,
                "prompt_tokens": 0,
                "completion_tokens": 0,
                "total_cost_microcents": 0,
                "trace_id": "",
            },
        )
        assert rec.id == "trace-abc123"
        assert rec.tenant == "local"
        assert rec.kind == "chat.completions"
        assert rec.summary == "chat completion via mock"

    def test_from_attributes_pattern(self):
        """Verify TraceRecord supports from_attributes for ORM deserialization."""
        rec = TraceRecord.model_validate(
            {
                "id": "trace-xyz",
                "created_at": "2026-01-01T00:00:00Z",
                "tenant": "org-1",
                "kind": "mcp.intercept",
                "summary": "mcp tool call intercepted",
                "tracevault_meta": {
                    "tenant": "org-1",
                    "model": "gpt-4o",
                    "prompt_tokens": 0,
                    "completion_tokens": 0,
                    "total_cost_microcents": 0,
                    "trace_id": "trace-xyz",
                },
            },
            from_attributes=True,
        )
        assert rec.id == "trace-xyz"
        assert rec.kind == "mcp.intercept"
        assert rec.tracevault_meta.model == "gpt-4o"


class TestTraceQuery:
    """TraceQuery shape and default values."""

    def test_defaults(self):
        q = TraceQuery()
        assert q.tenant is None
        assert q.limit == 50
        assert q.cursor is None
        assert q.cursor_created_at_ms is None

    def test_with_tenant(self):
        q = TraceQuery(tenant="tenant-a")
        assert q.tenant == "tenant-a"


class TestInMemoryTraceStore:
    """InMemoryTraceStore record, query, cursor pagination, tenant filter."""

    def setup_method(self):
        self.store = InMemoryTraceStore()

    def test_record_and_query_round_trip(self):
        """Record then query returns the same record."""
        store = self.store
        rec = make_trace_record("local", "chat.completions", "test round-trip")
        store.record(rec)

        query = TraceQuery(limit=50)
        results = store.query(query)
        assert len(results) == 1
        assert results[0].id == rec.id
        assert results[0].tenant == "local"
        assert results[0].kind == "chat.completions"

    def test_cursor_pagination_walking_pages(self):
        """Walk the store three records at a time; every page must be newest-first
        and together the pages must cover all records exactly once."""
        store = self.store
        base = datetime(2026, 1, 1, tzinfo=timezone.utc).isoformat()
        for i in range(10):
            rec = make_trace_record("local", "chat.completions", f"record {i}")
            # Set a deterministic created_at by modifying the record after creation
            rec.created_at = base
            store.record(rec)

        # Walk the store three records at a time
        seen: set[str] = set()
        cursor_b64: Optional[str] = None
        pages = 0
        while True:
            query = TraceQuery(limit=3)
            if cursor_b64 is not None:
                query.cursor = cursor_b64
                decoded = decode_cursor(cursor_b64)
                if decoded:
                    query.cursor_created_at_ms = decoded["created_at_ms"]

            page = store.query(query)
            if not page:
                break
            pages += 1
            for record in page:
                assert record.id not in seen, f"record {record.id} returned twice"
                seen.add(record.id)
            # Check newest-first within page
            for i in range(len(page) - 1):
                k1 = (
                    int(datetime.fromisoformat(page[i].created_at.replace("Z", "+00:00")).timestamp() * 1000),
                    uuid.UUID(page[i].id),
                )
                k2 = (
                    int(datetime.fromisoformat(page[i + 1].created_at.replace("Z", "+00:00")).timestamp() * 1000),
                    uuid.UUID(page[i + 1].id),
                )
                assert k1 > k2, f"page not newest-first: {k1} vs {k2}"
            # Set cursor to boundary of last record (base64 encoded)
            last = page[-1]
            ms = int(datetime.fromisoformat(last.created_at.replace("Z", "+00:00")).timestamp() * 1000)
            cursor_b64 = base64.b64encode(f"{ms}|{last.id}".encode()).decode()
            if len(page) < 3:
                break

        assert len(seen) == 10, f"pagination must cover every record, saw {len(seen)}"
        assert pages == 4, f"10 records at page size 3 = 3/3/3/1, got {pages} pages"

    def test_tenant_filter(self):
        """Tenant filter works correctly."""
        store = self.store
        # Use deterministic timestamps spaced apart to avoid millisecond collisions
        for i in range(3):
            rec = make_trace_record("tenant-a", "chat.completions", f"a{i}")
            rec.created_at = f"2026-01-01T00:00:{i:02d}+00:00"
            store.record(rec)
        for i in range(3):
            rec = make_trace_record("tenant-b", "chat.completions", f"b{i}")
            rec.created_at = f"2026-01-01T01:00:{i:02d}+00:00"
            store.record(rec)

        # Filtered query
        filtered = store.query(TraceQuery(limit=50, tenant="tenant-a"))
        assert len(filtered) == 3, f"only tenant-a records match, got {len(filtered)}"
        assert all(r.tenant == "tenant-a" for r in filtered)

        # No filter matches all
        all_records = store.query(TraceQuery(limit=50))
        assert len(all_records) == 6, f"no filter matches every tenant, got {len(all_records)}"
        assert any(r.tenant == "tenant-a" for r in all_records)
        assert any(r.tenant == "tenant-b" for r in all_records)

        # Cursor bound also applies to filtered query
        page = store.query(TraceQuery(limit=2, tenant="tenant-a"))
        last = page[-1]
        # Build cursor and set both cursor and cursor_created_at_ms manually
        last_ms = int(datetime.fromisoformat(last.created_at).timestamp() * 1000)
        cursor_b64 = f"{last_ms}|{last.id}"
        next_page = store.query(
            TraceQuery(cursor=cursor_b64, cursor_created_at_ms=last_ms, tenant="tenant-a", limit=2)
        )
        assert len(next_page) == 1, f"one tenant-a record is left after page one, got {len(next_page)}"
        assert not any(r.id == last.id for r in next_page), "the boundary record must not repeat"

    def test_meta_round_trip(self):
        """Test that tracevault_meta rounds through record+query."""
        store = self.store
        meta = {"tenant": "local", "model": "gpt-4o", "prompt_tokens": 10, "completion_tokens": 5, "total_cost_microcents": 123, "trace_id": "trace-abc"}
        rec = make_trace_record("local", "chat.completions", "test meta", tracevault_meta=meta)
        store.record(rec)

        query = TraceQuery(limit=50)
        results = store.query(query)
        assert len(results) == 1
        assert results[0].tracevault_meta.model == "gpt-4o"
        assert results[0].tracevault_meta.prompt_tokens == 10
        assert results[0].tracevault_meta.completion_tokens == 5
        assert results[0].tracevault_meta.total_cost_microcents == 123