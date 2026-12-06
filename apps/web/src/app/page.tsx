import Link from "next/link";

import { Badge } from "@/components/ui/Badge";
import { buttonClasses } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";

// The four surfaces, described the way the console actually works now —
// no build-stage placeholder copy on a marketing surface.
const surfaces = [
  {
    href: "/flamegraph",
    title: "Trace Flamegraph Timeline",
    description:
      "Live trace summaries from the Rust proxy trace store; select a trace to render its span waterfall with parent-chain depth.",
  },
  {
    href: "/policy-tester",
    title: "Policy Rule Tester",
    description:
      "Run redaction, shell/SQL denylist, and token-budget rules against text and read the verdict trace, span by span.",
  },
  {
    href: "/benchmark",
    title: "Rust vs Python Proxy Overhead",
    description:
      "Measured proxy-added latency and free-tier memory footprint from the committed benchmark artifact — the numbers, unedited.",
  },
  {
    href: "/cold-start",
    title: "Free-Tier Cold-Start Warm-Up",
    description:
      "Health pings with exponential backoff keep Render/HF-style hosts awake while you work; dismissible for the session.",
  },
];

// An illustrative receipt — the product artefact this vault stores.
// Clearly captioned as illustrative: a receipts vault never shows a
// sample without a label.
const receiptRows = [
  { name: "policy_scan", status: "ok", ms: 40 },
  { name: "upstream_call", status: "ok", ms: 250 },
  { name: "mock_upstream", status: "ok", ms: 180 },
  { name: "budget_reconcile", status: "error", ms: 60 },
] as const;

function statusTone(status: "ok" | "error") {
  return status === "ok" ? "positive" : "danger";
}

export default function HomePage() {
  return (
    <div className="mx-auto max-w-vault px-4">
      {/* Hero: one focal point — the vault's own receipt as the artefact. */}
      <section className="grid gap-10 py-14 lg:grid-cols-[1.1fr_0.9fr] lg:items-center lg:gap-14">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.2em] text-teal-600">
            AI observability & lineage
          </p>
          <h1 className="mt-4 font-display text-display-lg font-semibold text-ink">
            A vault of receipts you can audit.
          </h1>
          <p className="mt-5 max-w-xl text-lg leading-relaxed text-ink-500">
            TraceVault is deterministic tracing, replay, and policy
            enforcement for tool-calling LLM agents: a Rust axum policy proxy,
            a Python trajectory replay service, and this console. Every call
            leaves a receipt — spans, tool arguments, and verdicts you can read
            back.
          </p>
          <div className="mt-8 flex flex-wrap items-center gap-3">
            <Link
              href="/flamegraph"
              className={buttonClasses("primary", "md", "px-6")}
            >
              Open the flamegraph
            </Link>
            <Link
              href="/policy-tester"
              className={buttonClasses("secondary", "md", "px-6")}
            >
              Test a policy rule
            </Link>
          </div>
          <dl className="mt-10 flex flex-wrap gap-x-10 gap-y-4 text-sm">
            {[
              ["Policy proxy", "Rust · axum"],
              ["Replay service", "Python"],
              ["Console", "Next.js"],
            ].map(([term, value]) => (
              <div key={term}>
                <dt className="text-xs uppercase tracking-wide text-ink-500">
                  {term}
                </dt>
                <dd className="nums mt-1 font-mono text-ink">{value}</dd>
              </div>
            ))}
          </dl>
        </div>

        {/* The artefact: one trace receipt, tabular and monospaced. */}
        <Card className="overflow-hidden">
          <div className="flex items-center justify-between border-b border-hairline bg-paper px-5 py-4">
            <div>
              <p className="text-xs uppercase tracking-wide text-ink-500">
                Trace receipt
              </p>
              <p className="mt-1 font-mono text-sm text-ink">
                trc_9f2c…e41b
              </p>
            </div>
            <Badge variant="positive">verified</Badge>
          </div>
          <table className="nums w-full text-sm">
            <thead>
              <tr className="border-b border-hairline text-left text-xs uppercase tracking-wide text-ink-500">
                <th className="px-3 py-2 font-medium sm:px-5">Span</th>
                <th className="px-3 py-2 font-medium sm:px-5">Status</th>
                <th className="whitespace-nowrap px-3 py-2 text-right font-medium sm:px-5">
                  Duration
                </th>
              </tr>
            </thead>
            <tbody>
              {receiptRows.map((row) => (
                <tr key={row.name} className="border-b border-hairline">
                  <td className="max-w-[9rem] truncate px-3 py-3 font-mono text-ink-700 sm:max-w-none sm:px-5">
                    {row.name}
                  </td>
                  <td className="px-3 py-3 sm:px-5">
                    <Badge variant={statusTone(row.status)} size="sm">
                      {row.status}
                    </Badge>
                  </td>
                  <td className="nums whitespace-nowrap px-3 py-3 text-right font-mono text-ink-700 sm:px-5">
                    {row.ms} ms
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="border-t border-hairline bg-paper px-5 py-3 text-xs text-ink-500">
            Illustrative receipt — the live list is in the flamegraph.
          </p>
        </Card>
      </section>

      {/* Surfaces: a ledger index, one focal point above, rhythm below. */}
      <section aria-labelledby="surfaces-heading" className="pb-16">
        <h2
          id="surfaces-heading"
          className="font-display text-display-sm font-semibold text-ink"
        >
          The console
        </h2>
        <ul className="mt-6 border-t border-hairline">
          {surfaces.map((surface, index) => (
            <li key={surface.href} className="border-b border-hairline">
              <Link
                href={surface.href}
                className="group grid gap-2 py-5 transition-colors hover:bg-teal-50/50 sm:grid-cols-[3rem_1fr_auto] sm:items-baseline sm:gap-6 sm:px-2"
              >
                <span className="nums font-mono text-sm text-ink-500">
                  {String(index + 1).padStart(2, "0")}
                </span>
                <span>
                  <span className="font-display text-lg font-semibold text-ink group-hover:text-teal-700">
                    {surface.title}
                  </span>
                  <span className="mt-1 block max-w-2xl text-sm leading-relaxed text-ink-500">
                    {surface.description}
                  </span>
                </span>
                <span
                  aria-hidden="true"
                  className="hidden text-ink-500 transition-transform group-hover:translate-x-1 group-hover:text-teal-600 sm:block"
                >
                  →
                </span>
              </Link>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}