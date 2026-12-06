"use client";

import { useState, useEffect, useCallback } from "react";
import { TraceRecord, TracesListResponse } from "@/types";
import { fetchTracesPaginated } from "@/lib/api";
import { Badge } from "@/components/ui/Badge";
import { Button, buttonClasses } from "@/components/ui/Button";
import { Input } from "@/components/ui/Input";

interface TraceListProps {
  onSelect: (traceId: string) => void;
  initialTenant?: string;
  pageSize?: number;
}

function formatCreatedAt(createdAt: string): string {
  // The Rust proxy serializes timestamps with nanosecond precision
  // (e.g. "2026-12-04T17:11:13.739353100Z"); JavaScript's Date parses at
  // most 3 fractional digits, so trim the fraction before parsing.
  const normalized = createdAt.replace(/(\.\d{3})\d+/, "$1");
  const date = new Date(normalized);
  if (Number.isNaN(date.getTime())) return createdAt;
  return new Intl.DateTimeFormat("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

function TraceRow({
  trace,
  onSelect,
}: {
  trace: TraceRecord;
  onSelect: (traceId: string) => void;
}) {
  const costMicrocents = trace.tracevault_meta.total_cost_microcents;
  const secretMatches = trace.tracevault_meta.secret_matches_redacted;

  return (
    <tr className="border-b border-hairline transition-colors last:border-b-0 hover:bg-teal-50/50">
      {/* The trace id is the row's keyboard-operable control — a real,
          full-height button filling the first cell (a 44px touch target),
          so tab and touch users can select without a mouse. */}
      <td className="p-0 align-middle">
        <button
          type="button"
          onClick={() => onSelect(trace.id)}
          className="id-chip inline-flex h-11 w-full max-w-[16rem] items-center truncate text-left transition-colors hover:border-teal-300 hover:text-teal-700"
          title={`Select trace ${trace.id}`}
        >
          {trace.id}
        </button>
      </td>
      <td className="p-3 align-middle text-ink-700">{trace.kind}</td>
      <td className="max-w-[18rem] truncate p-3 align-middle text-ink-500">
        {trace.summary}
      </td>
      <td className="nums whitespace-nowrap p-3 align-middle font-mono text-xs text-ink-500">
        {formatCreatedAt(trace.created_at)}
      </td>
      <td className="p-3 align-middle">
        <Badge variant="neutral" size="sm">
          {trace.tenant}
        </Badge>
      </td>
      <td className="nums whitespace-nowrap p-3 align-middle font-mono text-xs text-ink-700">
        {costMicrocents}µc
        {secretMatches > 0 && (
          <Badge variant="danger" size="sm" className="ml-2">
            {secretMatches}+ redacted
          </Badge>
        )}
      </td>
    </tr>
  );
}

export function TraceList({
  onSelect,
  initialTenant,
  pageSize = 20,
}: TraceListProps) {
  const [traces, setTraces] = useState<TraceRecord[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [hasMore, setHasMore] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [tenantFilter, setTenantFilter] = useState<string | undefined>(
    initialTenant,
  );
  const [isLoadingMore, setIsLoadingMore] = useState(false);

  const loadTraces = useCallback(
    async (tenant: string | undefined, cursor?: string | null) => {
      setLoading(true);
      setError(null);
      setIsLoadingMore(true);
      try {
        const response: TracesListResponse = await fetchTracesPaginated(
          tenant ?? undefined,
          cursor ?? undefined,
          pageSize,
        );
        setTraces((prev) => {
          if (cursor == null || cursor === "") {
            return response.traces;
          }
          return [...prev, ...response.traces];
        });
        setCursor(response.next_cursor ?? null);
        if (response.next_cursor != null) {
          setHasMore(true);
        } else {
          setHasMore(false);
        }
      } catch (err) {
        setError(
          err instanceof Error ? err.message : "Failed to load traces",
        );
      } finally {
        setLoading(false);
        setIsLoadingMore(false);
      }
    },
    [pageSize],
  );

  // Initial load or when tenant filter changes
  useEffect(() => {
    loadTraces(tenantFilter ?? undefined, null);
  }, [tenantFilter, loadTraces]);

  const handleClearFilter = () => {
    setTenantFilter(undefined);
    loadTraces(undefined, null);
  };

  const loadMore = useCallback(() => {
    if (!hasMore || isLoadingMore) return;
    loadTraces(tenantFilter ?? undefined, cursor ?? undefined);
  }, [hasMore, isLoadingMore, loadTraces, tenantFilter, cursor]);

  // Compute table rows
  let tableRows: React.ReactNode;
  if (traces.length > 0) {
    tableRows = traces.map((trace, _i) => (
      <TraceRow key={trace.id} trace={trace} onSelect={onSelect} />
    ));
  } else if (loading) {
    // Skeleton rows during initial load — the ledger's loading receipt.
    tableRows = [...Array(6)].map((_, i) => (
      <tr key={i} className="border-b border-hairline last:border-b-0">
        <td className="p-3">
          <div className="h-6 w-32 animate-pulse rounded-control bg-paper-sunken" />
        </td>
        <td className="p-3">
          <div className="h-4 w-16 animate-pulse rounded-control bg-paper-sunken" />
        </td>
        <td className="p-3">
          <div className="h-4 w-40 animate-pulse rounded-control bg-paper-sunken" />
        </td>
        <td className="p-3">
          <div className="h-4 w-24 animate-pulse rounded-control bg-paper-sunken" />
        </td>
        <td className="p-3">
          <div className="h-6 w-20 animate-pulse rounded-control bg-paper-sunken" />
        </td>
        <td className="p-3">
          <div className="h-4 w-12 animate-pulse rounded-control bg-paper-sunken" />
        </td>
      </tr>
    ));
  } else {
    // Empty state — a dead end gets a way out.
    tableRows = (
      <tr>
        <td colSpan={6} className="p-10">
          <div className="mx-auto flex max-w-sm flex-col items-center gap-3 text-center">
            <p className="font-display text-base font-semibold text-ink">
              No traces in the vault
            </p>
            <p className="text-sm leading-relaxed text-ink-500">
              {tenantFilter !== undefined
                ? `Nothing filed under tenant "${tenantFilter}". Clear the filter to see every trace.`
                : "Send a request through the policy proxy and its receipt will appear here."}
            </p>
            {tenantFilter !== undefined && (
              <Button variant="secondary" onClick={handleClearFilter}>
                Clear filter
              </Button>
            )}
          </div>
        </td>
      </tr>
    );
  }

  // Compute load more button
  let loadMoreBtn: React.ReactNode | null;
  if (hasMore && !loading && !isLoadingMore) {
    loadMoreBtn = (
      <div className="pt-2 text-center">
        <Button variant="secondary" onClick={loadMore}>
          Load more
        </Button>
      </div>
    );
  } else {
    loadMoreBtn = null;
  }

  return (
    <div className="space-y-4">
      {/* Filter form */}
      <div className="flex flex-col gap-2 sm:flex-row">
        <div className="flex-1">
          <Input
            type="text"
            aria-label="Filter by tenant"
            placeholder="Filter by tenant…"
            value={tenantFilter ?? ""}
            onChange={(e) => {
              const val = (e.target as HTMLInputElement).value.trim();
              setTenantFilter(val ? val : undefined);
            }}
          />
        </div>
        <Button variant="secondary" onClick={handleClearFilter}>
          Clear
        </Button>
      </div>

      {/* Traces table — wide on purpose: the ledger keeps a real minimum
          width and scrolls INSIDE the card (never the document), so
          scrolled columns stay readable instead of squeezing every cell. */}
      <div className="overflow-hidden rounded-surface border border-hairline bg-paper-raised shadow-lift">
        <div className="overflow-x-auto">
          <table className="nums min-w-[52rem] text-sm">
            <thead>
              <tr className="border-b border-hairline text-left text-xs uppercase tracking-wide text-ink-500">
                <th className="whitespace-nowrap px-3 py-2 font-medium">Trace</th>
                <th className="whitespace-nowrap px-3 py-2 font-medium">Kind</th>
                <th className="px-3 py-2 font-medium">Summary</th>
                <th className="whitespace-nowrap px-3 py-2 font-medium">Created</th>
                <th className="whitespace-nowrap px-3 py-2 font-medium">Tenant</th>
                <th className="whitespace-nowrap px-3 py-2 font-medium">Cost</th>
              </tr>
            </thead>
            <tbody>{tableRows}</tbody>
          </table>
        </div>
      </div>

      {/* Error banner (outside table) */}
      {error && (
        <div
          role="alert"
          className="flex flex-wrap items-center gap-3 rounded-control border border-verdict-deny/30 bg-verdict-deny/10 p-3 text-sm text-verdict-deny"
        >
          <span className="font-medium">{error}</span>
          <button
            className={buttonClasses("ghost", "md", "text-verdict-deny underline underline-offset-2")}
            onClick={() => {
              setError(null);
              loadTraces(tenantFilter ?? undefined, cursor);
            }}
          >
            Retry
          </button>
        </div>
      )}

      {/* Load more footer */}
      {loadMoreBtn}
    </div>
  );
}