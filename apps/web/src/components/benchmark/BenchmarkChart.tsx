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

import type { BenchmarkResults } from "@/types";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export interface BenchmarkChartProps {
  results: BenchmarkResults;
}

type Percentile = "p50" | "p95" | "p99";

const PERCENTILES: { value: Percentile; label: string }[] = [
  { value: "p50", label: "p50 (median)" },
  { value: "p95", label: "p95" },
  { value: "p99", label: "p99" },
];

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
 * Rust vs Python proxy overhead chart (µs -> ms), one selected percentile
 * across every measured QPS level, plus the percentile selector.
 */
export function BenchmarkChart({ results }: BenchmarkChartProps) {
  const [percentile, setPercentile] = useState<Percentile>("p50");

  const data = useMemo(() => {
    const qpsLevels = results.benchmark_config.qps_levels;
    return qpsLevels.map((qps) => {
      const rust = results.results.rust.by_qps[qps];
      const python = results.results.python.by_qps[qps];
      return {
        qps: `${qps}`,
        rust: rust ? rust.overhead_us[`${percentile}_us`] / 1000 : 0,
        python: python ? python.overhead_us[`${percentile}_us`] / 1000 : 0,
      };
    });
  }, [results, percentile]);

  const missing =
    Object.keys(results.results.rust.by_qps).length === 0 ||
    Object.keys(results.results.python.by_qps).length === 0;

  if (missing) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Proxy overhead chart</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="flex h-64 items-center justify-center rounded-md border border-dashed border-slate-300 text-sm text-slate-500">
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
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <CardTitle>Rust vs Python proxy overhead</CardTitle>
            <CardDescription>
              Proxy-added latency (ms, lower is better) across the measured
              QPS levels.
            </CardDescription>
          </div>
          <label className="text-sm">
            <span className="sr-only">Percentile</span>
            <select
              className="rounded-md border border-slate-300 px-3 py-1.5 text-sm"
              value={percentile}
              onChange={(e) => setPercentile(e.target.value as Percentile)}
            >
              {PERCENTILES.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
        </div>
      </CardHeader>
      <CardContent>
        <div className="h-72 w-full">
          <ResponsiveContainer width="100%" height="100%">
            <BarChart data={data}>
              <CartesianGrid strokeDasharray="3 3" />
              <XAxis dataKey="qps" />
              <YAxis unit=" ms" />
              <Tooltip />
              <Legend />
              <Bar dataKey="rust" name="Rust (axum)" fill="#0f172a" />
              <Bar dataKey="python" name="Python (FastAPI)" fill="#94a3b8" />
            </BarChart>
          </ResponsiveContainer>
        </div>
        <p className="mt-2 text-xs text-slate-500">
          Measured {results.timestamp_utc} on {results.hardware.cpu_model} (
          {results.hardware.os}); see benchmarks/REPORT.md for the caveats.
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
  const group = results.results[engine].by_qps[qps];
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
        <div className="overflow-x-auto">
          <table className="min-w-full text-sm">
            <thead>
              <tr className="border-b border-slate-200 text-left text-xs uppercase tracking-wide text-slate-400">
                <th className="py-2 pr-4">QPS</th>
                <th className="py-2 pr-4">Rust idle</th>
                <th className="py-2 pr-4">Rust loaded</th>
                <th className="py-2 pr-4">Python idle</th>
                <th className="py-2 pr-4">Python loaded</th>
              </tr>
            </thead>
            <tbody>
              {qpsLevels.map((qps) => {
                const rust = rssAt(results, "rust", qps);
                const python = rssAt(results, "python", qps);
                return (
                  <tr key={qps} className="border-b border-slate-100">
                    <td className="py-2 pr-4 font-medium text-slate-700">
                      {qps}
                    </td>
                    <td className="py-2 pr-4 text-slate-600">
                      {rust.idle.toFixed(1)}
                    </td>
                    <td className="py-2 pr-4 text-slate-600">
                      {rust.loaded.toFixed(1)}
                    </td>
                    <td className="py-2 pr-4 text-slate-600">
                      {python.idle.toFixed(1)}
                    </td>
                    <td className="py-2 pr-4 text-slate-600">
                      {python.loaded.toFixed(1)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </CardContent>
    </Card>
  );
}