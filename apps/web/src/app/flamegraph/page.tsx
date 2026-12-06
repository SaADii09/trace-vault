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
    <div className="mx-auto max-w-vault px-4 py-10">
      <header className="max-w-2xl">
        <p className="text-xs font-semibold uppercase tracking-[0.2em] text-teal-600">
          The hero artefact
        </p>
        <h1 className="mt-3 font-display text-display-md font-semibold text-ink">
          Trace Flamegraph Timeline
        </h1>
        <p className="mt-3 leading-relaxed text-ink-500">
          Live trace summaries from the proxy trace store (GET /v1/traces);
          select a trace to render its span waterfall.
        </p>
      </header>

      {/* The flamegraph is the artefact: it takes the wider rail. Both rails
          carry min-w-0 so a wide ledger table scrolls INSIDE its card
          instead of blowing out the grid item's min-content width (the
          classic grid min-width:auto blowout that overflowed the
          document at 768px). */}
      <div className="mt-8 grid gap-6 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
        <section aria-labelledby="trace-list-heading" className="min-w-0">
          <h2
            id="trace-list-heading"
            className="text-xs font-semibold uppercase tracking-wide text-ink-500"
          >
            Trace ledger
          </h2>
          <div className="mt-3">
            <TraceList onSelect={setSelectedTraceId} />
          </div>
        </section>

        {/* The lineage spine: one hairline connecting the ledger to the
              waterfall — the app's namesake thread, made visible. */}
        <section
          aria-labelledby="trace-detail-heading"
          className="min-w-0 space-y-4 lg:border-l lg:border-hairline lg:pl-6"
        >
          <h2
            id="trace-detail-heading"
            className="text-xs font-semibold uppercase tracking-wide text-ink-500"
          >
            Span waterfall
          </h2>
          {selectedTraceId && (
            <p className="nums text-sm text-ink-500">
              Selected trace{" "}
              <span className="id-chip ml-1">{selectedTraceId}</span>
            </p>
          )}

          {selectedTraceId ? (
            <FlamegraphView trace={SAMPLE_TRACE} />
          ) : (
            <FlamegraphView trace={null} />
          )}
        </section>
      </div>

      {/* Provenance, filed quietly at the foot of the page — the artefact
          itself never carries a warning banner. */}
      <p className="mt-8 border-t border-hairline pt-4 text-xs leading-relaxed text-ink-500">
        Provenance: span detail is sample data — GET /v1/traces returns trace
        summaries (with tracevault_meta) only; a span-detail endpoint is not
        part of the proxy contract yet. The trace ledger above is live.
      </p>
    </div>
  );
}