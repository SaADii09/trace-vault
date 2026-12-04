import type { Metadata } from "next";

import resultsJson from "../../../../../benchmarks/results.json";

import type { BenchmarkResults } from "@/types";

import { BenchmarkChart, RssComparisonTable } from "@/components/benchmark/BenchmarkChart";
import { MetricCard } from "@/components/benchmark/MetricCard";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export const metadata: Metadata = {
  title: "Proxy Overhead Benchmark",
};

/** The committed Step 4 measurement artifact, typed against the real shape. */
const results: BenchmarkResults = resultsJson;

/** QPS level highlighted in the metric cards (the middle measured level). */
const HIGHLIGHT_QPS = 50;

function formatMicros(micros: number): string {
  return `${(micros / 1000).toFixed(2)} ms`;
}

export default function BenchmarkPage() {
  const rust = results.results.rust.by_qps[HIGHLIGHT_QPS];
  const python = results.results.python.by_qps[HIGHLIGHT_QPS];
  const highlighted = rust && python ? HIGHLIGHT_QPS : null;

  return (
    <div className="mx-auto max-w-5xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">
          Rust vs Python Proxy Overhead Chart
        </h1>
        <p className="mt-2 text-slate-600">
          Measured proxy-added overhead and memory footprint from the Step 4
          benchmark run (committed artifact benchmarks/results.json, measured{" "}
          {results.timestamp_utc} on {results.hardware.cpu_model}).
        </p>
      </header>

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <MetricCard
          label="Rust p50 overhead"
          value={rust ? formatMicros(rust.overhead_us.p50_us) : "—"}
          hint={highlighted ? `at ${highlighted} QPS` : "no data"}
          tone="positive"
        />
        <MetricCard
          label="Rust p99 overhead"
          value={rust ? formatMicros(rust.overhead_us.p99_us) : "—"}
          hint={highlighted ? `at ${highlighted} QPS` : "no data"}
          tone="positive"
        />
        <MetricCard
          label="Python p50 overhead"
          value={python ? formatMicros(python.overhead_us.p50_us) : "—"}
          hint={highlighted ? `at ${highlighted} QPS` : "no data"}
          tone="warning"
        />
        <MetricCard
          label="Python p99 overhead"
          value={python ? formatMicros(python.overhead_us.p99_us) : "—"}
          hint={highlighted ? `at ${highlighted} QPS` : "no data"}
          tone="warning"
        />
      </div>

      <BenchmarkChart results={results} />
      <RssComparisonTable results={results} />

      <Card>
        <CardHeader>
          <CardTitle>Raw artifact</CardTitle>
          <CardDescription>
            The full measurement file this page renders.
          </CardDescription>
        </CardHeader>
        <CardContent className="text-sm">
          <a
            className="text-slate-700 underline underline-offset-2 hover:text-slate-900"
            href="https://github.com/SaADii09/trace-vault/blob/main/benchmarks/results.json"
            target="_blank"
            rel="noreferrer"
          >
            benchmarks/results.json
          </a>
          <span className="text-slate-500"> on GitHub</span>
          <p className="mt-2 text-xs text-slate-500">
            Payload model {results.benchmark_config.payload_model},{" "}
            {results.benchmark_config.payload_chars} chars/request,{" "}
            {results.benchmark_config.runs_per_config} runs per QPS level; see
            benchmarks/REPORT.md for caveats.
          </p>
        </CardContent>
      </Card>
    </div>
  );
}