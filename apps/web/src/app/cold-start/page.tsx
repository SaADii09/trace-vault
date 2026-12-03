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
          Keeps free-tier instances warm by pinging the proxy and replay health
          endpoints on a schedule.
        </p>
      </header>

      {/* Static mock of the banner; Step 6 makes it a live client component. */}
      <div
        role="status"
        className="flex items-center justify-between gap-4 rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-900"
      >
        <span>
          Warming up free-tier instances — pinging
          {" "}
          <span className="font-mono">NEXT_PUBLIC_PROXY_URL/health</span>
          {" "}and{" "}
          <span className="font-mono">NEXT_PUBLIC_REPLAY_URL/health</span>{" "}
          every 5 minutes.
        </span>
        <span className="inline-block rounded-full bg-amber-200 px-2.5 py-0.5 text-xs font-medium">
          Step 6 preview
        </span>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Planned in Step 6</CardTitle>
          <CardDescription>
            A dismissible client banner that keeps Render / HF Spaces free-tier
            instances warm during demonstrations.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="list-inside list-disc text-sm text-slate-600">
            <li>Periodic fetchProxyHealth() and fetchReplayHealth() calls from lib/api.ts.</li>
            <li>Visible status per service: warm, cold, or unreachable.</li>
            <li>Configurable interval and dismiss state persisted per session.</li>
          </ul>
        </CardContent>
      </Card>
    </div>
  );
}
