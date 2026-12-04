"use client";

import { useState } from "react";
import type { Trace } from "@/types";

import { TraceList } from "@/components/flamegraph/TraceList";
import { FlamegraphView } from "@/components/flamegraph/FlamegraphView";

/**
 * Sample span timeline for the waterfall.
 *
 * Contract note: the Rust proxy exposes `GET /v1/traces`, which returns
 * TraceRecord summaries (including tracevault_meta) — there is no
 * span-detail endpoint yet. This sample keeps the waterfall demonstrable
 * until a detail route exists; the trace summary data on the left is real
 * (fetched live from the proxy).
 */
const SAMPLE_TRACE: Trace = {
  id: "sample-trace",
  tenantId: "tenant-alpha",
  createdAt: "2026-12-04T00:00:00.000Z",
  model: "gpt-4o-mini",
  totalDurationMs: 320,
  spans: [
    {
      id: "span-root",
      parentId: null,
      name: "request",
      startMs: 0,
      durationMs: 320,
      status: "ok",
    },
    {
      id: "span-policy",
      parentId: "span-root",
      name: "policy_scan",
      startMs: 5,
      durationMs: 40,
      status: "ok",
    },
    {
      id: "span-upstream",
      parentId: "span-root",
      name: "upstream_call",
      startMs: 50,
      durationMs: 250,
      status: "ok",
    },
    {
      id: "span-mock",
      parentId: "span-upstream",
      name: "mock_upstream",
      startMs: 60,
      durationMs: 180,
      status: "ok",
    },
    {
      id: "span-reconcile",
      parentId: "span-root",
      name: "budget_reconcile",
      startMs: 260,
      durationMs: 60,
      status: "error",
    },
  ],
  toolCalls: [
    {
      id: "tc-1",
      name: "web_search",
      argumentsJson: JSON.stringify(
        { query: "axum tower layer ordering", max_results: 3 },
        null,
        2,
      ),
      resultJson: JSON.stringify(
        { results: ["docs.rs/axum", "docs.rs/tower"], cached: false },
        null,
        2,
      ),
      durationMs: 180,
    },
    {
      id: "tc-2",
      name: "budget_check",
      argumentsJson: JSON.stringify({ tenant: "tenant-alpha" }, null, 2),
      resultJson: null,
      durationMs: 12,
    },
  ],
};

export default function FlamegraphPage() {
  const [selectedTraceId, setSelectedTraceId] = useState<string | null>(null);

  return (
    <div className="mx-auto max-w-7xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">
          Trace Flamegraph Timeline
        </h1>
        <p className="mt-2 text-slate-600">
          Live trace summaries from the proxy trace store (GET /v1/traces);
          select a trace to render its span waterfall.
        </p>
      </header>

      <div className="grid gap-6 lg:grid-cols-2">
        <section aria-labelledby="trace-list-heading">
          <h2 id="trace-list-heading" className="sr-only">
            Trace list
          </h2>
          <TraceList onSelect={setSelectedTraceId} />
        </section>

        <section aria-labelledby="trace-detail-heading" className="space-y-4">
          <div>
            <h2
              id="trace-detail-heading"
              className="text-lg font-semibold text-slate-900"
            >
              Span waterfall
            </h2>
            {selectedTraceId && (
              <p className="mt-1 text-sm text-slate-500">
                Selected trace{" "}
                <span className="font-mono text-slate-700">
                  {selectedTraceId}
                </span>
              </p>
            )}
          </div>

          {selectedTraceId ? (
            <>
              <p
                className="rounded-md border border-amber-200 bg-amber-50 p-3 text-xs text-amber-800"
                role="note"
              >
                Span detail shown is sample data: GET /v1/traces returns trace
                summaries (with tracevault_meta) only — a span-detail endpoint
                is not part of the proxy contract yet. The trace list on the
                left is live.
              </p>
              <FlamegraphView trace={SAMPLE_TRACE} />
            </>
          ) : (
            <FlamegraphView trace={null} />
          )}
        </section>
      </div>
    </div>
  );
}