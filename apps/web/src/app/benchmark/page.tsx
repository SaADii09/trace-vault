import type { Metadata } from "next";

import resultsJson from "../../../../../benchmarks/results.json";

import type { BenchmarkByQpsQps, BenchmarkResults } from "@/types";

import {
  BenchmarkChart,
  RssComparisonTable,
} from "@/components/benchmark/BenchmarkChart";
import { MetricCard } from "@/components/benchmark/MetricCard";
import { Badge } from "@/components/ui/Badge";
import { buttonClasses } from "@/components/ui/Button";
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
  const rust: BenchmarkByQpsQps | undefined =
    results.results.rust.by_qps[HIGHLIGHT_QPS];
  const python: BenchmarkByQpsQps | undefined =
    results.results.python.by_qps[HIGHLIGHT_QPS];
  const highlighted = rust && python ? HIGHLIGHT_QPS : null;

  // Rust-vs-Python headroom at the highlighted level, derived from the
  // committed artifact (never hardcoded).
  const p50Ratio =
    rust && python ? python.overhead_us.p50_us / rust.overhead_us.p50_us : null;

  return (
    <div className="mx-auto max-w-vault px-4 py-10">
      <header className="max-w-2xl">
        <p className="text-xs font-semibold uppercase tracking-[0.2em] text-teal-600">
          Step 4 benchmark
        </p>
        <h1 className="mt-3 font-display text-display-md font-semibold text-ink">
          Rust vs Python proxy overhead
        </h1>
        <p className="mt-3 leading-relaxed text-ink-500">
          Measured proxy-added overhead and memory footprint from the Step 4
          benchmark run (committed artifact benchmarks/results.json, measured{" "}
          <span className="nums">{results.timestamp_utc}</span> on{" "}
          {results.hardware.cpu_model}).
        </p>
      </header>

      {/* Focal hierarchy: two engine groups (Rust the hero, Python the
          comparison), not four equal competitors. */}
      <section aria-labelledby="overhead-heading" className="mt-10">
        <h2
          id="overhead-heading"
          className="font-display text-xl font-semibold tracking-tight text-ink"
        >
          Proxy-added overhead at {HIGHLIGHT_QPS} QPS
        </h2>
        <p className="mt-1 text-sm text-ink-500">
          Medians across{" "}
          <span className="nums">
            {results.benchmark_config.runs_per_config}
          </span>{" "}
          independent full-restart runs, from the committed artifact.
        </p>

        <div className="mt-4 grid gap-6 lg:grid-cols-2">
          <section aria-labelledby="rust-heading">
            <div className="flex flex-wrap items-center gap-2">
              <span
                aria-hidden="true"
                className="h-2.5 w-2.5 rounded-full bg-ink"
              />
              <h3
                id="rust-heading"
                className="font-display text-lg font-semibold text-ink"
              >
                Rust (axum)
              </h3>
              {p50Ratio !== null ? (
                <Badge variant="positive">
                  ≈<span className="nums">{p50Ratio.toFixed(1)}</span>× lower
                  p50
                </Badge>
              ) : null}
            </div>
            <div className="mt-3 grid gap-4 sm:grid-cols-2">
              <MetricCard
                label="p50 overhead"
                value={rust ? formatMicros(rust.overhead_us.p50_us) : "—"}
                hint={highlighted ? `at ${highlighted} QPS` : "no data"}
                tone="positive"
              />
              <MetricCard
                label="p99 overhead"
                value={rust ? formatMicros(rust.overhead_us.p99_us) : "—"}
                hint={highlighted ? `at ${highlighted} QPS` : "no data"}
                tone="positive"
              />
            </div>
          </section>

          <section aria-labelledby="python-heading">
            <div className="flex flex-wrap items-center gap-2">
              <span
                aria-hidden="true"
                className="h-2.5 w-2.5 rounded-full bg-teal-300"
              />
              <h3
                id="python-heading"
                className="font-display text-lg font-semibold text-ink"
              >
                Python (FastAPI)
              </h3>
              <Badge variant="neutral">{results.results.python.status}</Badge>
            </div>
            <div className="mt-3 grid gap-4 sm:grid-cols-2">
              <MetricCard
                label="p50 overhead"
                value={python ? formatMicros(python.overhead_us.p50_us) : "—"}
                hint={highlighted ? `at ${highlighted} QPS` : "no data"}
                tone="warning"
              />
              <MetricCard
                label="p99 overhead"
                value={python ? formatMicros(python.overhead_us.p99_us) : "—"}
                hint={highlighted ? `at ${highlighted} QPS` : "no data"}
                tone="warning"
              />
            </div>
          </section>
        </div>
      </section>

      <div className="mt-10 space-y-6">
        <BenchmarkChart results={results} />
        <RssComparisonTable results={results} />

        <Card>
          <CardHeader>
            <CardTitle>Raw artifact</CardTitle>
            <CardDescription>
              The full measurement file this page renders.
            </CardDescription>
          </CardHeader>
          <CardContent>
            <div className="flex flex-wrap items-center gap-3">
              <a
                className={buttonClasses("secondary", "md")}
                href="https://github.com/SaADii09/trace-vault/blob/main/benchmarks/results.json"
                target="_blank"
                rel="noreferrer"
              >
                <span className="font-mono text-xs">
                  benchmarks/results.json
                </span>
              </a>
              <span className="text-sm text-ink-500">on GitHub</span>
            </div>
            <p className="nums mt-3 text-xs text-ink-500">
              Payload model {results.benchmark_config.payload_model},{" "}
              {results.benchmark_config.payload_chars} chars/request,{" "}
              {results.benchmark_config.runs_per_config} runs per QPS level;
              see benchmarks/REPORT.md for caveats.
            </p>
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
