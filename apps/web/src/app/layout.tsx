import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";

import { Analytics } from "@vercel/analytics/react";

import { ColdStartBanner } from "@/components/ColdStartBanner";

import "./globals.css";

export const metadata: Metadata = {
  title: {
    default: "TraceVault",
    template: "%s | TraceVault",
  },
  description:
    "Trace, replay, and policy testing for tool-calling LLM proxies — Rust proxy, Python replay, Next.js UI.",
};

const navItems = [
  { href: "/", label: "Home" },
  { href: "/flamegraph", label: "Flamegraph" },
  { href: "/policy-tester", label: "Policy Tester" },
  { href: "/benchmark", label: "Benchmark" },
  { href: "/cold-start", label: "Cold-Start" },
];

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body className="flex min-h-screen flex-col">
        <ColdStartBanner />
        <header className="border-b border-slate-200 bg-white">
          <div className="mx-auto flex max-w-5xl items-center justify-between px-4 py-3">
            <Link href="/" className="text-lg font-bold text-slate-900">
              TraceVault
            </Link>
            <nav aria-label="Main navigation">
              <ul className="flex items-center gap-4 text-sm text-slate-600">
                {navItems.map((item) => (
                  <li key={item.href}>
                    <Link
                      href={item.href}
                      className="hover:text-slate-900 hover:underline"
                    >
                      {item.label}
                    </Link>
                  </li>
                ))}
              </ul>
            </nav>
          </div>
        </header>
        <main className="flex-1">{children}</main>
        <footer className="border-t border-slate-200 bg-white">
          <div className="mx-auto max-w-5xl px-4 py-4 text-xs text-slate-500">
            TraceVault — Rust policy proxy, Python trajectory replay, and the
            Step 6 UI (flamegraph, policy tester, benchmark, cold-start).
          </div>
        </footer>
        <Analytics />
      </body>
    </html>
  );
}
