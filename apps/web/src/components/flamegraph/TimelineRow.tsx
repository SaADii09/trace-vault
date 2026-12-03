"use client";

import type { TraceSpan } from "@/types";

import { cn, formatMs } from "@/lib/utils";

export interface TimelineRowProps {
  span: TraceSpan;
  /** Total trace duration used to scale the bar (milliseconds). */
  totalDurationMs: number;
  /** Nesting depth used for indentation. */
  depth?: number;
  onSelect?: (spanId: string) => void;
}

/**
 * Single waterfall row of the flamegraph timeline.
 * Step 6 will extend this with flame-style stacked rendering and hover tooltips.
 */
export function TimelineRow({
  span,
  totalDurationMs,
  depth = 0,
  onSelect,
}: TimelineRowProps) {
  const leftPercent =
    totalDurationMs > 0 ? (span.startMs / totalDurationMs) * 100 : 0;
  const widthPercent =
    totalDurationMs > 0
      ? Math.max((span.durationMs / totalDurationMs) * 100, 1)
      : 1;

  return (
    <div className="flex items-center gap-3 border-b border-slate-100 py-1.5 text-sm last:border-b-0">
      <span
        className="w-56 shrink-0 truncate text-slate-700"
        style={{ paddingLeft: `${depth * 12}px` }}
      >
        {span.name}
      </span>
      <div className="relative h-4 flex-1 rounded bg-slate-100">
        <button
          type="button"
          aria-label={`Select span ${span.name}`}
          title={`${span.name} — ${formatMs(span.durationMs)}`}
          className={cn(
            "absolute top-0 h-4 rounded transition-colors",
            span.status === "error"
              ? "bg-red-500 hover:bg-red-400"
              : "bg-slate-500 hover:bg-slate-400",
          )}
          style={{
            left: `${leftPercent}%`,
            width: `${widthPercent}%`,
          }}
          onClick={() => onSelect?.(span.id)}
        />
      </div>
      <span className="w-20 shrink-0 text-right text-xs text-slate-500">
        {formatMs(span.durationMs)}
      </span>
    </div>
  );
}
