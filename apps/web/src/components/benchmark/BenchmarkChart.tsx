"use client";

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

import type { BenchmarkResult } from "@/types";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export interface BenchmarkChartProps {
  results: BenchmarkResult[];
}

/**
 * Rust vs Python proxy overhead chart (added p50/p95/p99 ms).
 * Step 1 stub: placeholder without results; recharts bar chart otherwise.
 * Step 6 will feed real data from benchmarks/results.json.
 */
export function BenchmarkChart({ results }: BenchmarkChartProps) {
  if (results.length === 0) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Proxy overhead chart</CardTitle>
          <CardDescription>
            Step 6 will load benchmark data from benchmarks/results.json.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex h-64 items-center justify-center rounded-md border border-dashed border-slate-300 text-sm text-slate-500">
            Benchmark chart placeholder (Step 6)
          </div>
        </CardContent>
      </Card>
    );
  }

  const data = results.map((result) => ({
    engine: result.engine,
    "p50 (ms)": result.overhead.p50Ms,
    "p95 (ms)": result.overhead.p95Ms,
    "p99 (ms)": result.overhead.p99Ms,
  }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>Rust vs Python proxy overhead</CardTitle>
        <CardDescription>
          Added latency percentiles against the local mock upstream.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <div className="h-64 w-full">
          <ResponsiveContainer width="100%" height="100%">
            <BarChart data={data}>
              <CartesianGrid strokeDasharray="3 3" />
              <XAxis dataKey="engine" />
              <YAxis unit=" ms" />
              <Tooltip />
              <Legend />
              <Bar dataKey="p50 (ms)" fill="#0f172a" />
              <Bar dataKey="p95 (ms)" fill="#475569" />
              <Bar dataKey="p99 (ms)" fill="#94a3b8" />
            </BarChart>
          </ResponsiveContainer>
        </div>
      </CardContent>
    </Card>
  );
}
