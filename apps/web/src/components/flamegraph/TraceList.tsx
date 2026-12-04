"use client";

import { useState, useEffect, useCallback } from "react";
import { cn } from "@/lib/utils";
import { TraceRecord, TracesListResponse } from "@/types";
import { fetchTracesPaginated } from "@/lib/api";
import { Badge } from "@/components/ui/Badge";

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
    <tr
      className={cn(
        "hover:bg-slate-50 transition-colors",
        "cursor-pointer",
      )}
      onClick={() => onSelect(trace.id)}
    >
      <td className="p-3 align-middle text-slate-700 font-medium">
        {trace.id}
      </td>
      <td className="p-3 align-middle text-slate-600">{trace.kind}</td>
      <td className="p-3 align-middle text-slate-600">{trace.summary}</td>
      <td className="p-3 align-middle text-slate-500 text-xs">
        {formatCreatedAt(trace.created_at)}
      </td>
      <td className="p-3 align-middle text-slate-600">{trace.tenant}</td>
      <td className="p-3 align-middle">
        <span className="font-mono text-xs">{costMicrocents}µc</span>
        {secretMatches > 0 && (
          <Badge variant="danger" size="sm">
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
    // Skeleton rows during initial load
    tableRows = [...Array(6)].map((_, _i) => (
      <tr key={_i} className="hover:bg-transparent transition-colors">
        <td className="p-3 align-middle text-slate-700 font-medium" />
        <td className="p-3 align-middle text-slate-600" />
        <td className="p-3 align-middle text-slate-600" />
        <td className="p-3 align-middle text-slate-500 text-xs" />
        <td className="p-3 align-middle text-slate-600" />
        <td className="p-3 align-middle" />
      </tr>
    ));
  } else {
    // Empty state - no traces and not loading
    tableRows = (
      <tr>
        <td colSpan={6} className="p-6 text-center text-slate-500">
          {tenantFilter !== undefined ? "No traces for this tenant" : "No traces found"}{" "}
          <span className="font-medium" onClick={handleClearFilter}>
            clear filter
          </span>
        </td>
      </tr>
    );
  }

  // Compute load more button
  let loadMoreBtn: React.ReactNode | null;
  if (hasMore && !loading && !isLoadingMore) {
    const label = cursor ? "Load more" : "No more traces";
    loadMoreBtn = (
      <div className="p-3 text-center">
        <button
          className={cn(
            "rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-600 hover:bg-slate-50",
            "cursor-pointer",
          )}
          onClick={loadMore}
        >
          {label}
        </button>
      </div>
    );
  } else {
    loadMoreBtn = null;
  }

  return (
    <div className="space-y-4">
      {/* Filter form */}
      <div className="rounded-lg border border-slate-200 p-4">
        <div className="flex flex-col sm:flex-row gap-2">
          <div className="flex-1">
            <input
              type="text"
              placeholder="Filter by tenant..."
              value={tenantFilter ?? ""}
              onChange={(e) => {
                const val = (e.target as HTMLInputElement).value.trim();
                setTenantFilter(val ? val : undefined);
              }}
            />
          </div>
          <button
            onClick={handleClearFilter}
            className={cn(
              "rounded-md border border-slate-300 px-2 py-1.5 text-sm text-slate-600 hover:bg-slate-50",
              "hover:text-slate-900",
            )}
          >
            Clear
          </button>
        </div>
      </div>

      {/* Traces table */}
      <div className="overflow-hidden rounded-lg border border-slate-200">
        <table className="min-w-full">
          <tbody>{tableRows}</tbody>
        </table>
      </div>

      {/* Error banner (outside table) */}
      {error && (
        <div className="p-3 rounded bg-red-100 text-red-800 text-sm mb-4">
          <span className="font-medium">{error}</span>
          <button
            className="ml-2 text-blue-600 underline underline-offset-2 cursor-pointer"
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