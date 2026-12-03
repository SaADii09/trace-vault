"use client";

import type { Trace } from "@/types";

import { TimelineRow } from "@/components/flamegraph/TimelineRow";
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
 * Step 1 stub: renders a placeholder without a trace, and a simple span
 * waterfall once a trace is provided. Step 6 will add the interactive
 * waterfall, span selection, and proxy trace store wiring (/v1/traces).
 */
export function FlamegraphView({ trace, onSelectSpan }: FlamegraphViewProps) {
  if (!trace) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>No trace selected</CardTitle>
          <CardDescription>
            Step 6 will wire this view to the proxy trace store at /v1/traces.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex h-40 items-center justify-center rounded-md border border-dashed border-slate-300 text-sm text-slate-500">
            Flamegraph timeline placeholder (Step 6)
          </div>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Trace {trace.id}</CardTitle>
        <CardDescription>
          {trace.spans.length} spans over {trace.totalDurationMs.toFixed(1)} ms
          {" "}
          — model {trace.model} — tenant {trace.tenantId}
        </CardDescription>
      </CardHeader>
      <CardContent>
        <div className="rounded-md border border-slate-200 p-3">
          {trace.spans.map((span) => (
            <TimelineRow
              key={span.id}
              span={span}
              totalDurationMs={trace.totalDurationMs}
              onSelect={onSelectSpan}
            />
          ))}
        </div>
      </CardContent>
    </Card>
  );
}
