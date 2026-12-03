import type { Metadata } from "next";

import { FlamegraphView } from "@/components/flamegraph/FlamegraphView";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export const metadata: Metadata = {
  title: "Trace Flamegraph Timeline",
};

export default function FlamegraphPage() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">
          Trace Flamegraph Timeline
        </h1>
        <p className="mt-2 text-slate-600">
          Interactive span waterfall fed by the proxy trace store (GET
          /v1/traces).
        </p>
      </header>
      <FlamegraphView trace={null} />
      <Card>
        <CardHeader>
          <CardTitle>Planned in Step 6</CardTitle>
          <CardDescription>
            Load traces from NEXT_PUBLIC_PROXY_URL, render the waterfall with
            FlamegraphView and TimelineRow, and support span selection.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="list-inside list-disc text-sm text-slate-600">
            <li>Fetch traces by tenant via lib/api.ts fetchTraces().</li>
            <li>Scale rows by span startMs / durationMs against the trace total.</li>
            <li>Highlight error spans and tool-call boundaries.</li>
          </ul>
        </CardContent>
      </Card>
    </div>
  );
}
