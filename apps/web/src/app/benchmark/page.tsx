import type { Metadata } from "next";

import { BenchmarkChart } from "@/components/benchmark/BenchmarkChart";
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

export default function BenchmarkPage() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">
          Rust vs Python Proxy Overhead Chart
        </h1>
        <p className="mt-2 text-slate-600">
          Added p50/p95/p99 ms and idle/loaded RSS MB measured against the local
          mock upstream (Step 4 produces benchmarks/results.json).
        </p>
      </header>
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <MetricCard
          label="Rust p50 overhead"
          value="—"
          hint="Populated in Step 6 from results.json"
        />
        <MetricCard
          label="Rust p99 overhead"
          value="—"
          hint="Populated in Step 6 from results.json"
        />
        <MetricCard
          label="Python p50 overhead"
          value="—"
          hint="Populated in Step 6 from results.json"
        />
        <MetricCard
          label="Python p99 overhead"
          value="—"
          hint="Populated in Step 6 from results.json"
        />
      </div>
      <BenchmarkChart
        results={{
          schema_version: "1.0.0",
          timestamp_utc: "",
          hardware: {
            cpu_cores_logical: 0,
            cpu_model: "",
            os: "",
            python_version: "",
            rust_version: "",
            total_ram_gb: 0,
          },
          benchmark_config: {
            concurrency: "",
            duration_seconds: 0,
            payload_chars: 0,
            payload_model: "",
            qps_levels: [],
            rss_sample_interval_ms: 0,
            runs_per_config: 0,
            warmup_seconds: 0,
          },
          results: {
            rust: {
              baseline_direct_mock_us: {
                failed_requests: 0,
                max_us: 0,
                mean_us: 0,
                min_us: 0,
                percentiles: { p50_us: 0, p95_us: 0, p99_us: 0 },
                samples: 0,
                stddev_us: 0,
              },
              by_qps: {},
              proxy: "",
              status: "",
            },
            python: {
              baseline_direct_mock_us: {
                failed_requests: 0,
                max_us: 0,
                mean_us: 0,
                min_us: 0,
                percentiles: { p50_us: 0, p95_us: 0, p99_us: 0 },
                samples: 0,
                stddev_us: 0,
              },
              by_qps: {},
              proxy: "",
              status: "",
            },
          },
          notes: { general: [], python: [], rust: [] },
        }}
      />
      <Card>
        <CardHeader>
          <CardTitle>Planned in Step 6</CardTitle>
          <CardDescription>
            Feed BenchmarkChart with BenchmarkResult entries and surface RSS
            memory metrics in MetricCard tiles.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="list-inside list-disc text-sm text-slate-600">
            <li>Percentile bars per engine (Rust axum vs Python FastAPI).</li>
            <li>Idle vs loaded RSS MB comparison tiles.</li>
            <li>Link back to the raw benchmarks/results.json artifact.</li>
          </ul>
        </CardContent>
      </Card>
    </div>
  );
}
