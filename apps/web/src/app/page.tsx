import Link from "next/link";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

const features = [
  {
    href: "/flamegraph",
    title: "Trace Flamegraph Timeline",
    description:
      "Interactive span waterfall fed by the Rust proxy trace store. Stub in Step 1; built in Step 6.",
  },
  {
    href: "/policy-tester",
    title: "Policy Rule Tester",
    description:
      "Test redaction, shell/SQL denylist, and token budget rules against sample text. Stub in Step 1; built in Step 6.",
  },
  {
    href: "/benchmark",
    title: "Rust vs Python Proxy Overhead Chart",
    description:
      "Added p50/p95/p99 ms and idle/loaded RSS MB from benchmarks/results.json. Stub in Step 1; built in Step 6.",
  },
  {
    href: "/cold-start",
    title: "Free-Tier Cold-Start Warm-Up Banner",
    description:
      "Banner that pings free-tier instances to keep them warm. Stub in Step 1; built in Step 6.",
  },
];

export default function HomePage() {
  return (
    <div className="mx-auto max-w-5xl px-4 py-10">
      <section className="mb-8">
        <h1 className="text-3xl font-bold text-slate-900">TraceVault</h1>
        <p className="mt-2 max-w-2xl text-slate-600">
          Deterministic tracing, replay, and policy enforcement for tool-calling
          LLM agents. Rust proxy, Python replay service, and this Next.js
          console.
        </p>
      </section>
      <section aria-label="Feature screens">
        <div className="grid gap-4 sm:grid-cols-2">
          {features.map((feature) => (
            <Link key={feature.href} href={feature.href} className="group">
              <Card className="h-full transition-shadow group-hover:shadow-md">
                <CardHeader>
                  <CardTitle>{feature.title}</CardTitle>
                  <CardDescription>{feature.description}</CardDescription>
                </CardHeader>
                <CardContent>
                  <span className="inline-block rounded-full bg-slate-100 px-2.5 py-0.5 text-xs font-medium text-slate-600">
                    Step 6 work
                  </span>
                </CardContent>
              </Card>
            </Link>
          ))}
        </div>
      </section>
    </div>
  );
}
