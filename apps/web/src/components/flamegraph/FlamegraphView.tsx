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
        {/* The card title names the loaded trace; with no trace the section
            heading above owns the "Span waterfall" label — a card never
            repeats its own section's heading. */}
        {trace && (
          <CardTitle className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span className="font-mono id-chip">{trace.id}</span>
            <span className="text-ink-500">tenant</span>
            <span className="font-mono text-base text-ink-700">
              {trace.tenantId}
            </span>
            <span className="text-ink-500">model</span>
            <span className="font-mono text-base text-ink-700">
              {trace.model}
            </span>
            <span className="text-ink-500">total</span>
            <span className="nums font-mono text-base text-ink">
              {trace.totalDurationMs.toFixed(1)} ms
            </span>
          </CardTitle>
        )}
        <CardDescription>
          {trace
            ? `${sortedSpans.length} spans over ${trace.totalDurationMs} ms — sorted by start time`
            : "Select a trace to render its span waterfall."}
        </CardDescription>
      </CardHeader>

      <CardContent>
        {/* Skeleton / empty state when no trace: a labelled path forward,
            never raw placeholder text. */}
        {!trace && (
          <div className="flex h-64 flex-col items-center justify-center gap-2 rounded-surface border border-dashed border-hairline-strong bg-paper p-6 text-center">
            <p className="font-display text-base font-semibold text-ink">
              No trace selected
            </p>
            <p className="max-w-xs text-sm leading-relaxed text-ink-500">
              Pick a trace from the ledger to render its span waterfall —
              every bar is one audited span, scaled against the trace total.
            </p>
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
          <details className="mt-4 rounded-surface border border-hairline bg-paper">
            <summary className="cursor-pointer px-4 py-2.5 font-medium text-ink-700 transition-colors hover:text-teal-700">
              Tool calls ({trace.toolCalls.length})
            </summary>
            <div className="space-y-2 border-t border-hairline p-3 text-xs text-ink-500">
              {trace.toolCalls.map((tc) => (
                <div
                  key={tc.id}
                  className="rounded-control border border-hairline bg-paper-raised p-3"
                >
                  <div className="nums font-medium text-ink-700">
                    {tc.name} — {tc.durationMs} ms
                  </div>
                  <div className="mt-2 break-all">
                    <strong className="text-ink-500">arguments:</strong>
                    <pre className="mt-1 whitespace-pre-wrap font-mono">
                      {tc.argumentsJson}
                    </pre>
                  </div>
                  {tc.resultJson ? (
                    <div className="mt-2 break-all">
                      <strong className="text-ink-500">result:</strong>
                      <pre className="mt-1 whitespace-pre-wrap font-mono">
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