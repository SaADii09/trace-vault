"use client";

import { useMemo, useState } from "react";

import {
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

import type { BenchmarkByQpsQps, BenchmarkEngine, BenchmarkResults } from "@/types";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/Table";

export interface BenchmarkChartProps {
  results: BenchmarkResults;
}

type Percentile = "p50" | "p95" | "p99";

const PERCENTILES: { value: Percentile; label: string }[] = [
  { value: "p50", label: "p50 (median)" },
  { value: "p95", label: "p95" },
  { value: "p99", label: "p99" },
];

// Chart palette mirrored from tailwind.config.js (recharts needs literal
// color strings, not class tokens): ink #0A0F0D, teal-300 #7FC2B4, ink-500
// #35443E, hairline rgba(10, 15, 13, 0.10). Rust is the primary series
// (ink), Python the comparison (teal-300).
const CHART_COLORS = {
  rust: "#0A0F0D",
  python: "#7FC2B4",
  axisText: "#35443E",
  axisLine: "rgba(10, 15, 13, 0.18)",
  grid: "rgba(10, 15, 13, 0.10)",
  cursor: "rgba(10, 15, 13, 0.05)",
} as const;

/** Median of a numeric list (even counts average the two middle values). */
function median(values: number[]): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[mid]
    : (sorted[mid - 1] + sorted[mid]) / 2;
}

/**
 * Overhead for one engine at one QPS level, in milliseconds, or null when
 * the level is absent from the artifact. A missing level must never become
 * a silent 0 — a row of zero-height bars is indistinguishable from a chart
 * that failed to render.
 */
function overheadMs(
  results: BenchmarkResults,
  engine: BenchmarkEngine,
  qps: number,
  percentile: Percentile,
): number | null {
  const group: BenchmarkByQpsQps | undefined = results.results[engine].by_qps[qps];
  const micros = group?.overhead_us[`${percentile}_us`];
  return typeof micros === "number" ? micros / 1000 : null;
}

/**
 * Rust vs Python proxy overhead chart (µs -> ms), one selected percentile
 * across every measured QPS level, plus the percentile selector.
 */
export function BenchmarkChart({ results }: BenchmarkChartProps) {
  const [percentile, setPercentile] = useState<Percentile>("p50");

  const data = useMemo(() => {
    const qpsLevels = results.benchmark_config.qps_levels;
    return qpsLevels.map((qps) => ({
      qps: `${qps}`,
      rust: overheadMs(results, "rust", qps, percentile),
      python: overheadMs(results, "python", qps, percentile),
    }));
  }, [results, percentile]);

  // QPS levels listed in the config but absent from either engine's
  // by_qps — surfaced in the footnote instead of drawn as zero bars.
  const missingLevels = useMemo(() => {
    const qpsLevels = results.benchmark_config.qps_levels;
    return qpsLevels.filter(
      (qps) =>
        overheadMs(results, "rust", qps, percentile) === null ||
        overheadMs(results, "python", qps, percentile) === null,
    );
  }, [results, percentile]);

  const hasData = data.some((row) => row.rust !== null || row.python !== null);

  if (!hasData) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Proxy overhead chart</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="flex h-64 items-center justify-center rounded-surface border border-dashed border-hairline-strong bg-paper-sunken text-sm text-ink-500">
            No benchmark data in results.json — run the Step 4 benchmark
            first.
          </div>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card>
      <CardHeader>
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <CardTitle>Rust vs Python proxy overhead</CardTitle>
            <CardDescription>
              Proxy-added latency (ms, lower is better) across the measured
              QPS levels.
            </CardDescription>
          </div>
          <div>
            <label htmlFor="percentile-select" className="sr-only">
              Percentile
            </label>
            <select
              id="percentile-select"
              className="h-11 rounded-control border border-hairline-strong bg-paper-raised px-3 text-sm text-ink transition-colors hover:border-teal-300"
              value={percentile}
              onChange={(e) => setPercentile(e.target.value as Percentile)}
            >
              {PERCENTILES.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </div>
        </div>
      </CardHeader>
      <CardContent>
        {/* Explicit numeric height + no entrance animation: the bar rects
            are laid out from the first measured frame, so a late
            ResponsiveContainer measurement can never leave the bars at
            zero height while the axes and legend still show. */}
        <ResponsiveContainer width="100%" height={320}>
          <BarChart data={data}>
            <CartesianGrid
              vertical={false}
              stroke={CHART_COLORS.grid}
              strokeDasharray="3 3"
            />
            <XAxis
              dataKey="qps"
              tick={{ fill: CHART_COLORS.axisText, fontSize: 12 }}
              tickLine={false}
              axisLine={{ stroke: CHART_COLORS.axisLine }}
              tickMargin={8}
            />
            <YAxis
              unit=" ms"
              tick={{ fill: CHART_COLORS.axisText, fontSize: 12 }}
              tickLine={false}
              axisLine={false}
            />
            <Tooltip
              cursor={{ fill: CHART_COLORS.cursor }}
              contentStyle={{
                backgroundColor: "#FFFFFF",
                border: "1px solid rgba(10, 15, 13, 0.18)",
                borderRadius: "10px",
                fontFamily: "var(--font-mono)",
                fontSize: "12px",
                color: "#0A0F0D",
              }}
              formatter={(
                value: number | string | Array<number | string>,
              ) => `${Number(value).toFixed(2)} ms`}
            />
            <Legend
              wrapperStyle={{
                paddingTop: "8px",
                fontSize: "12px",
                color: CHART_COLORS.axisText,
              }}
            />
            <Bar
              dataKey="rust"
              name="Rust (axum)"
              fill={CHART_COLORS.rust}
              isAnimationActive={false}
            />
            <Bar
              dataKey="python"
              name="Python (FastAPI)"
              fill={CHART_COLORS.python}
              isAnimationActive={false}
            />
          </BarChart>
        </ResponsiveContainer>
        <p className="nums mt-2 text-xs text-ink-500">
          Measured {results.timestamp_utc} on {results.hardware.cpu_model} (
          {results.hardware.os}); see benchmarks/REPORT.md for the caveats.
          {missingLevels.length > 0
            ? ` Missing QPS levels in the artifact: ${missingLevels.join(", ")}.`
            : ""}
        </p>
      </CardContent>
    </Card>
  );
}

export interface RssComparisonTableProps {
  results: BenchmarkResults;
}

/** Median RSS across runs at a QPS level, idle and loaded, per engine. */
function rssAt(
  results: BenchmarkResults,
  engine: "rust" | "python",
  qps: number,
): { idle: number; loaded: number } {
  const group: BenchmarkByQpsQps | undefined = results.results[engine].by_qps[qps];
  if (!group || group.runs.length === 0) return { idle: 0, loaded: 0 };
  return {
    idle: median(group.runs.map((run) => run.rss_idle_mb)),
    loaded: median(group.runs.map((run) => run.rss_loaded_mb)),
  };
}

/** Resident-set-size comparison table across QPS levels (MiB). */
export function RssComparisonTable({ results }: RssComparisonTableProps) {
  const qpsLevels = results.benchmark_config.qps_levels;
  return (
    <Card>
      <CardHeader>
        <CardTitle>Memory footprint (RSS)</CardTitle>
        <CardDescription>
          Median MiB across runs per QPS level; free-tier footprint matters.
        </CardDescription>
      </CardHeader>
      <CardContent>
        {/* Contained scroll: wide ledger rows scroll inside the card,
            never the document. */}
        <Table className="min-w-[34rem]">
          <TableHeader>
            <TableRow>
              <TableHead className="whitespace-nowrap">QPS</TableHead>
              <TableHead className="whitespace-nowrap text-right">Rust idle</TableHead>
              <TableHead className="whitespace-nowrap text-right">Rust loaded</TableHead>
              <TableHead className="whitespace-nowrap text-right">Python idle</TableHead>
              <TableHead className="whitespace-nowrap text-right">Python loaded</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {qpsLevels.map((qps) => {
              const rust = rssAt(results, "rust", qps);
              const python = rssAt(results, "python", qps);
              return (
                <TableRow key={qps}>
                  <TableCell className="whitespace-nowrap font-medium text-ink">
                    {qps}
                  </TableCell>
                  <TableCell className="whitespace-nowrap text-right font-mono">
                    {rust.idle.toFixed(1)}
                  </TableCell>
                  <TableCell className="whitespace-nowrap text-right font-mono">
                    {rust.loaded.toFixed(1)}
                  </TableCell>
                  <TableCell className="whitespace-nowrap text-right font-mono">
                    {python.idle.toFixed(1)}
                  </TableCell>
                  <TableCell className="whitespace-nowrap text-right font-mono">
                    {python.loaded.toFixed(1)}
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  );
}
