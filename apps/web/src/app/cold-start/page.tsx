import type { Metadata } from "next";
import type { ReactNode } from "react";

import { Badge } from "@/components/ui/Badge";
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

export const metadata: Metadata = {
  title: "Free-Tier Cold-Start Warm-Up",
};

// The real banner contract (src/components/ColdStartBanner.tsx), documented
// as a static read-mode page.
const HOW_STEPS: { title: string; body: ReactNode }[] = [
  {
    title: "Ping both services",
    body: (
      <>
        Pings <span className="id-chip">PROXY_URL/health</span> and{" "}
        <span className="id-chip">REPLAY_URL/health</span> — the first check
        lands ~1.5 seconds after load, then every 5 minutes on a recursive{" "}
        <span className="font-mono text-xs">setTimeout</span> loop.
      </>
    ),
  },
  {
    title: "Classify each response",
    body: (
      <>
        Every check resolves to <strong>warm</strong> (2xx under 2s),{" "}
        <strong>cold</strong> (2xx slower than 2s), or{" "}
        <strong>unreachable</strong> (network error, non-2xx, or a hung check
        past the 5s timeout). Status glyphs (● / ■ / ▲) carry the state
        without relying on color alone.
      </>
    ),
  },
  {
    title: "Back off on failures",
    body: (
      <>
        Each consecutive failed cycle doubles the interval — 5 min → 10 min →
        20 min — capped at a 30-minute ceiling. A healthy check resets the
        failure count and the loop returns to its base cadence.
      </>
    ),
  },
  {
    title: "Pause when hidden",
    body: (
      <>
        The polling loop holds while the tab is hidden and pings immediately
        when it becomes visible again (<span className="font-mono text-xs">visibilitychange</span>
        ), so background tabs never burn free-tier request quotas.
      </>
    ),
  },
  {
    title: "Stay dismissible",
    body: (
      <>
        <strong>Ping now</strong> runs a check on demand;{" "}
        <strong>Dismiss</strong> writes{" "}
        <span className="id-chip">tracevault_warmup_dismissed</span> to
        sessionStorage and hides the banner for the browser session.
      </>
    ),
  },
];

// Backoff arithmetic: BASE_INTERVAL_MS * 2^failures, capped at the ceiling.
const BACKOFF_ROWS: { failures: string; interval: string }[] = [
  { failures: "0 (healthy)", interval: "5 min" },
  { failures: "1", interval: "10 min" },
  { failures: "2", interval: "20 min" },
  { failures: "3 or more", interval: "30 min (ceiling)" },
];

// Illustrative snapshot — the live strip above the header shows real values.
const STRIP_ROWS: {
  service: string;
  glyph: string;
  status: string;
  badge: "positive" | "warning";
  latency: string;
}[] = [
  {
    service: "Proxy",
    glyph: "●",
    status: "warm",
    badge: "positive",
    latency: "84 ms",
  },
  {
    service: "Replay",
    glyph: "■",
    status: "cold",
    badge: "warning",
    latency: "2,412 ms",
  },
];

const STATES: { glyph: string; tone: string; label: string; meaning: string }[] =
  [
    {
      glyph: "●",
      tone: "text-verdict-allow",
      label: "warm",
      meaning: "2xx response in under 2 seconds.",
    },
    {
      glyph: "■",
      tone: "text-verdict-warn",
      label: "cold",
      meaning: "2xx response slower than 2 seconds — up, but waking.",
    },
    {
      glyph: "▲",
      tone: "text-verdict-deny",
      label: "unreachable",
      meaning:
        "Network error, non-2xx response, or no answer within the 5-second check timeout.",
    },
    {
      glyph: "○",
      tone: "text-ink-500",
      label: "checking",
      meaning: "No completed check yet — the first moments after load.",
    },
  ];

export default function ColdStartPage() {
  return (
    <div className="mx-auto max-w-vault px-4 py-10">
      <header className="max-w-2xl">
        <p className="text-xs font-semibold uppercase tracking-[0.2em] text-teal-600">
          Operations · warm-up
        </p>
        <h1 className="mt-3 font-display text-display-md font-semibold text-ink">
          Free-tier cold-start warm-up
        </h1>
        <p className="mt-3 leading-relaxed text-ink-500">
          Keeps free-tier instances warm by pinging the proxy and replay
          health endpoints on a schedule. The live banner is rendered on every
          page from the root layout — you are seeing its status strip at the
          top of this window right now.
        </p>
      </header>

      <div className="mt-10 grid gap-10 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)]">
        <section aria-labelledby="how-heading">
          <h2
            id="how-heading"
            className="font-display text-2xl font-semibold tracking-tight text-ink"
          >
            How the banner works
          </h2>
          <p className="mt-1 text-sm text-ink-500">
            A client component (<span className="id-chip">ColdStartBanner</span>
            ) mounted in the root layout.
          </p>
          <ol className="mt-4">
            {HOW_STEPS.map((step, index) => (
              <li
                key={step.title}
                className="ledger-rule flex gap-4 py-4 last:border-b-0"
              >
                <span
                  aria-hidden="true"
                  className="nums pt-0.5 font-mono text-xs text-teal-600"
                >
                  {String(index + 1).padStart(2, "0")}
                </span>
                <div>
                  <h3 className="text-base font-semibold text-ink">
                    {step.title}
                  </h3>
                  <p className="mt-1 text-sm leading-relaxed text-ink-500">
                    {step.body}
                  </p>
                </div>
              </li>
            ))}
          </ol>
        </section>

        <div className="space-y-8">
          <section aria-labelledby="backoff-heading">
            <h2
              id="backoff-heading"
              className="font-display text-2xl font-semibold tracking-tight text-ink"
            >
              The backoff schedule
            </h2>
            <Card className="mt-4">
              <CardHeader>
                <CardTitle>Check interval by failures</CardTitle>
                <CardDescription>
                  A cycle counts as failed when either service is
                  unreachable; a healthy check resets the count.
                </CardDescription>
              </CardHeader>
              <CardContent>
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>Consecutive failed cycles</TableHead>
                      <TableHead className="text-right">
                        Check interval
                      </TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {BACKOFF_ROWS.map((row) => (
                      <TableRow key={row.failures}>
                        <TableCell className="whitespace-nowrap">
                          {row.failures}
                        </TableCell>
                        <TableCell className="whitespace-nowrap text-right font-mono">
                          {row.interval}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </CardContent>
            </Card>
          </section>

          <section aria-labelledby="strip-heading">
            <h2
              id="strip-heading"
              className="font-display text-2xl font-semibold tracking-tight text-ink"
            >
              Reading the status strip
            </h2>
            <Card className="mt-4">
              <CardHeader>
                <CardTitle>One line per service</CardTitle>
                <CardDescription>
                  Glyph, state, and last-check latency.
                </CardDescription>
              </CardHeader>
              <CardContent>
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>Service</TableHead>
                      <TableHead>Status</TableHead>
                      <TableHead className="text-right">Latency</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {STRIP_ROWS.map((row) => (
                      <TableRow key={row.service}>
                        <TableCell className="whitespace-nowrap font-medium text-ink">
                          {row.service}
                        </TableCell>
                        <TableCell>
                          <Badge variant={row.badge}>
                            <span aria-hidden="true">{row.glyph}</span>
                            {row.status}
                          </Badge>
                        </TableCell>
                        <TableCell className="whitespace-nowrap text-right font-mono">
                          {row.latency}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
                <p className="mt-3 text-xs text-ink-500">
                  Illustrative snapshot — the live strip shows real values
                  from the latest cycle.
                </p>
              </CardContent>
            </Card>

            <dl className="mt-6">
              {STATES.map((state) => (
                <div
                  key={state.label}
                  className="ledger-rule flex items-baseline gap-3 py-3"
                >
                  <dt className="flex w-32 shrink-0 items-baseline gap-2 text-sm font-medium text-ink">
                    <span
                      aria-hidden="true"
                      className={`text-base ${state.tone}`}
                    >
                      {state.glyph}
                    </span>
                    {state.label}
                  </dt>
                  <dd className="text-sm leading-relaxed text-ink-500">
                    {state.meaning}
                  </dd>
                </div>
              ))}
            </dl>

            <p className="mt-4 text-xs leading-relaxed text-ink-500">
              The strip is a live region —{" "}
              <span className="id-chip">role=&quot;status&quot;</span> with{" "}
              <span className="id-chip">aria-live=&quot;polite&quot;</span> —
              so status changes are announced without interrupting.
            </p>
          </section>
        </div>
      </div>

      <section aria-labelledby="why-heading" className="mt-12 max-w-2xl">
        <h2
          id="why-heading"
          className="font-display text-2xl font-semibold tracking-tight text-ink"
        >
          Why it exists
        </h2>
        <p className="mt-3 leading-relaxed text-ink-500">
          Render-style free tiers and Hugging Face Spaces spin down after
          inactivity, so the first request after an idle period pays a cold
          start. The warm-up banner keeps the proxy and replay services awake
          during demos and grading runs, and its status strip is an honest
          at-a-glance health readout — when a service is unreachable, it says
          so instead of silently retrying.
        </p>
      </section>
    </div>
  );
}
