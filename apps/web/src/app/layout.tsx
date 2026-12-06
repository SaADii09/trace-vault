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

// Shared portfolio frame (identical across the five fleet apps): wordmark,
// Work · Resume · Contact. The interiors below stay 100% bespoke.
const portfolioNav = [
  { href: "/", label: "Work" },
  { href: "https://www.linkedin.com/in/saadahmad879/", label: "Resume" },
  { href: "https://github.com/SaADii09", label: "Contact" },
];

// Bespoke interior: the app's own surfaces.
const surfaceNav = [
  { href: "/", label: "Home" },
  { href: "/flamegraph", label: "Flamegraph" },
  { href: "/policy-tester", label: "Policy Tester" },
  { href: "/benchmark", label: "Benchmark" },
  { href: "/cold-start", label: "Cold-Start" },
];

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body className="flex min-h-screen flex-col bg-paper">
        <a
          href="#main"
          className="sr-only focus:not-sr-only focus:absolute focus:left-4 focus:top-4 focus:z-50 focus:rounded-control focus:bg-ink focus:px-4 focus:py-2 focus:text-paper"
        >
          Skip to content
        </a>
        <ColdStartBanner />
        <header className="border-b border-hairline bg-paper-raised">
          <div className="mx-auto flex max-w-vault items-center justify-between px-4 py-3">
            <Link
              href="/"
              className="font-display text-lg font-semibold tracking-tight text-ink"
            >
              SAAD AHMAD
            </Link>
            <nav aria-label="Portfolio">
              <ul className="flex items-center gap-5 text-sm text-ink-500">
                {portfolioNav.map((item) => (
                  <li key={item.label}>
                    <Link
                      href={item.href}
                      className="inline-block py-1 transition-colors hover:text-teal-600"
                      {...(item.href.startsWith("http")
                        ? { target: "_blank", rel: "noreferrer" }
                        : {})}
                    >
                      {item.label}
                    </Link>
                  </li>
                ))}
              </ul>
            </nav>
          </div>
          <nav
            aria-label="TraceVault surfaces"
            className="border-t border-hairline bg-paper"
          >
            {/* Contained scroll: five surfaces never overflow the document
                on a 375px phone — the strip scrolls inside itself. */}
            <ul className="mx-auto flex max-w-vault gap-1 overflow-x-auto px-4 text-sm whitespace-nowrap">
              {surfaceNav.map((item) => (
                <li key={item.href}>
                  <Link
                    href={item.href}
                    className="inline-block border-b-2 border-transparent px-3 py-3 text-ink-500 transition-colors hover:border-teal-300 hover:text-ink aria-[current=page]:border-teal-600 aria-[current=page]:text-ink"
                  >
                    {item.label}
                  </Link>
                </li>
              ))}
            </ul>
          </nav>
        </header>
        <main id="main" className="flex-1">
          {children}
        </main>
        <footer className="border-t border-hairline bg-paper-raised">
          <div className="mx-auto flex max-w-vault flex-col gap-1 px-4 py-5 text-sm text-ink-500 sm:flex-row sm:items-center sm:justify-between">
            <p>
              <span className="font-display font-semibold text-ink">
                trace-vault
              </span>{" "}
              — a vault of receipts you can audit: deterministic tracing,
              replay, and policy enforcement for tool-calling LLM agents.
            </p>
            <a
              href="https://github.com/SaADii09/trace-vault"
              target="_blank"
              rel="noreferrer"
              className="font-mono text-xs transition-colors hover:text-teal-600"
            >
              github.com/SaADii09/trace-vault
            </a>
          </div>
        </footer>
        <Analytics />
      </body>
    </html>
  );
}