"use client";

import { useMemo, useState } from "react";

import type { Trace } from "@/types";

import { TimelineRow } from "@/components/flamegraph/TimelineRow";
import { TraceDetailDrawer } from "@/components/flamegraph/TraceDetailDrawer";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export interface FlamegraphViewProps {
  trace: Trace | null;
  onSelectSpan?: (spanId: string) => void;
}

/**
 * Trace Flamegraph Timeline view.
 *
 * Waterfall rendering:
 *   - Header showing trace id, tenant, model, total duration
 *   - TimelineRow per span sorted by startMs (indentation from the real
 *     parentId ancestor chain, not a flat heuristic)
 *   - Tool-call section (trace level — the proxy's tool calls are not
 *     span-linked in the current contract)
 *   - Span selection wired to TraceDetailDrawer
 *
 * Contract note: `tracevault_meta` (secret matches, tokens, cost micro-cents)
 * lives on the list-level `TraceRecord` from `GET /v1/traces`, not on this
 * domain model — the caller renders it next to the trace list.
 */
export function FlamegraphView({ trace, onSelectSpan }: FlamegraphViewProps) {
  // Sorted spans by startMs for correct waterfall ordering
  const sortedSpans = useMemo(() => {
    if (!trace) return [];
    return [...trace.spans].sort((a, b) => a.startMs - b.startMs);
  }, [trace]);

  // Real nesting depth per span, walked up the parentId chain. Unknown or
  // cyclic parents (dangling ids) count as root, so the walk always ends.
  const depthById = useMemo(() => {
    const depths = new Map<string, number>();
    if (!trace) return depths;
    const byId = new Map(trace.spans.map((s) => [s.id, s]));
    const depthOf = (id: string, seen: Set<string>): number => {
      const cached = depths.get(id);
      if (cached !== undefined) return cached;
      const span = byId.get(id);
      if (!span || span.parentId === null || seen.has(span.parentId)) {
        depths.set(id, 0);
        return 0;
      }
      seen.add(id);
      const depth = 1 + depthOf(span.parentId, seen);
      depths.set(id, depth);
      return depth;
    };
    for (const span of trace.spans) depthOf(span.id, new Set<string>());
    return depths;
  }, [trace]);

  const [selectedSpanId, setSelectedSpanId] = useState<string | null>(null);

  return (
    <Card>
      <CardHeader>
        <CardTitle>
          {trace ? (
            <>
              Trace <span className="font-mono text-slate-500">{trace.id}</span>{" "}
              — tenant{" "}
              <span className="font-mono text-slate-500">
                {trace.tenantId}
              </span>{" "}
              — model{" "}
              <span className="font-mono text-slate-500">{trace.model}</span>{" "}
              — total duration{" "}
              <span className="font-mono text-slate-500">
                {trace.totalDurationMs.toFixed(1)} ms
              </span>
            </>
          ) : (
            "No trace selected"
          )}
        </CardTitle>
        <CardDescription>
          {trace
            ? `${sortedSpans.length} spans over ${
                trace.totalDurationMs
              } ms — sorted by start time`
            : "Select a trace to render its span waterfall."}
        </CardDescription>
      </CardHeader>

      <CardContent>
        {/* Skeleton when no trace */}
        {!trace && (
          <div className="h-64 rounded-md border border-slate-200 p-4 text-sm text-slate-500">
            Flamegraph placeholder — no trace loaded.
          </div>
        )}

        {/* The timeline rows */}
        {sortedSpans.map((span) => (
          <TimelineRow
            key={span.id}
            span={span}
            totalDurationMs={trace?.totalDurationMs ?? 0}
            depth={depthById.get(span.id) ?? 0}
            isSelected={selectedSpanId === span.id}
            onSelect={() => {
              setSelectedSpanId(span.id);
              onSelectSpan?.(span.id);
            }}
          />
        ))}

        {/* Tool calls (trace level; arguments/result formatted) */}
        {trace && trace.toolCalls.length > 0 && (
          <details className="mt-4 rounded border border-slate-200 bg-slate-50">
            <summary className="cursor-pointer px-3 py-2 font-medium text-slate-700">
              Tool calls ({trace.toolCalls.length})
            </summary>
            <div className="space-y-2 p-3 text-xs text-slate-500">
              {trace.toolCalls.map((tc) => (
                <div key={tc.id} className="rounded bg-slate-100 p-2">
                  <div className="font-medium text-slate-600">
                    {tc.name} — {tc.durationMs} ms
                  </div>
                  <div className="mt-1 break-all">
                    <strong>arguments:</strong>
                    <pre className="mt-1 whitespace-pre-wrap">
                      {tc.argumentsJson}
                    </pre>
                  </div>
                  {tc.resultJson ? (
                    <div className="mt-1 break-all">
                      <strong>result:</strong>
                      <pre className="mt-1 whitespace-pre-wrap">
                        {tc.resultJson}
                      </pre>
                    </div>
                  ) : null}
                </div>
              ))}
            </div>
          </details>
        )}

        {/* TraceDetailDrawer wired to span selection */}
        <TraceDetailDrawer
          selectedId={selectedSpanId}
          trace={trace}
          onClose={() => setSelectedSpanId(null)}
        />
      </CardContent>
    </Card>
  );
}