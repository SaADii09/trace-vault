"use client";

import type { TraceSpan } from "@/types";

import { cn, formatMs } from "@/lib/utils";

export interface TimelineRowProps {
  span: TraceSpan;
  /** Total trace duration used to scale the bar (milliseconds). */
  totalDurationMs: number;
  /** Nesting depth for indentation; 0 for root spans. Defaults to 0 unless
   * the span has a parent (FlamegraphView passes the real ancestor depth). */
  depth?: number;
  /** If true, this span is currently selected (for drawer highlighting). */
  isSelected?: boolean;
  /** Callback when the span is clicked. */
  onSelect?: (spanId: string) => void;
}

/**
 * Single waterfall row of the flamegraph timeline.
 *
 * The bar is positioned and scaled against `totalDurationMs`; color follows
 * the span status; the whole row is one interactive, keyboard-operable
 * button so there is no nested-interactive-element accessibility issue.
 */
export function TimelineRow({
  span,
  totalDurationMs,
  depth,
  isSelected,
  onSelect,
}: TimelineRowProps) {
  const indent = depth ?? (span.parentId != null ? 1 : 0);

  const leftPercent =
    totalDurationMs > 0 ? (span.startMs / totalDurationMs) * 100 : 0;
  const widthPercent =
    totalDurationMs > 0
      ? Math.max((span.durationMs / totalDurationMs) * 100, 1)
      : 1;

  return (
    <button
      type="button"
      className={cn(
        "flex w-full items-center gap-3 border-b border-hairline py-3 text-left text-sm last:border-b-0",
        isSelected ? "bg-teal-50" : "hover:bg-paper-sunken/60",
      )}
      onClick={() => onSelect?.(span.id)}
      aria-label={`${span.name} span, starts at ${formatMs(
        span.startMs,
      )}, duration ${span.durationMs} milliseconds, status ${span.status}`}
    >
      <span
        className="w-56 shrink-0 truncate font-mono text-xs text-ink-700"
        style={{ paddingLeft: `${indent * 12}px` }}
      >
        {span.name}
      </span>
      <div className="relative h-4 flex-1 rounded-full bg-paper-sunken">
        <span
          className={cn(
            "absolute top-0 h-4 rounded-full transition-colors",
            isSelected
              ? "bg-teal-600"
              : span.status === "error"
                ? "bg-verdict-deny"
                : "bg-teal-400",
          )}
          style={{
            left: `${leftPercent}%`,
            width: `${widthPercent}%`,
          }}
          title={`${span.name} — ${formatMs(span.durationMs)}`}
        />
      </div>
      <span className="nums w-20 shrink-0 text-right font-mono text-xs text-ink-500">
        {formatMs(span.durationMs)}
      </span>
    </button>
  );
}