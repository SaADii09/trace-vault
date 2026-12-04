import type { Metadata } from "next";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export const metadata: Metadata = {
  title: "Free-Tier Cold-Start Warm-Up",
};

export default function ColdStartPage() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">
          Free-Tier Cold-Start Warm-Up Banner
        </h1>
        <p className="mt-2 text-slate-600">
          Keeps free-tier instances warm by pinging the proxy and replay
          health endpoints on a schedule. The live banner is rendered on
          every page from the root layout — you are seeing its status strip at
          the top of this window right now.
        </p>
      </header>

      <Card>
        <CardHeader>
          <CardTitle>How the banner works</CardTitle>
          <CardDescription>
            Client component (src/components/ColdStartBanner.tsx) mounted in
            the root layout.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="list-inside list-disc text-sm text-slate-600">
            <li>
              Pings <span className="font-mono">PROXY_URL/health</span> and{" "}
              <span className="font-mono">REPLAY_URL/health</span> every 5
              minutes via a recursive setTimeout.
            </li>
            <li>
              Status per service: <strong>warm</strong> (2xx under 2s),{" "}
              <strong>cold</strong> (2xx slower than 2s),{" "}
              <strong>unreachable</strong> (network/non-2xx) — shown with
              color-blind-safe glyphs (● / ■ / ▲), not color alone.
            </li>
            <li>
              Exponential backoff doubles the interval on consecutive failures
              up to a 30-minute ceiling, then resets on a healthy check.
            </li>
            <li>
              The polling loop pauses while the tab is hidden (visibilitychange)
              and pings immediately when it becomes visible again.
            </li>
            <li>
              Ping now runs a check on demand; Dismiss hides the banner for
              the browser session (sessionStorage).
            </li>
            <li>
              Accessibility:{" "}
              <span className="font-mono">{'role="status"'}</span> with{" "}
              <span className="font-mono">{'aria-live="polite"'}</span>.
            </li>
          </ul>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Why it exists</CardTitle>
          <CardDescription>
            Deploy targets are free-tier first (Step 9 manifests).
          </CardDescription>
        </CardHeader>
        <CardContent>
          <p className="text-sm text-slate-600">
            Render-style free tiers and Hugging Face Spaces spin down after
            inactivity, so the first request after an idle period pays a cold
            start. The warm-up banner keeps the proxy and replay services
            awake during demos and grading runs, and its status strip is an
            honest at-a-glance health readout — when a service is unreachable,
            it says so instead of silently retrying.
          </p>
        </CardContent>
      </Card>
    </div>
  );
}