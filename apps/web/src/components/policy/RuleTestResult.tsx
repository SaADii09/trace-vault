"use client";

import type { McpInterceptResponse } from "@/types";

import { Badge } from "@/components/ui/Badge";
import { HighlightedText } from "@/components/policy/HighlightedText";

export interface RuleTestResultProps {
  /** The proxy's JSON-RPC response, or null when no test has run yet. */
  response: McpInterceptResponse | null;
  /** Transport-level error message (network / non-2xx), if any. */
  error: string | null;
  /** True while the intercept request is in flight. */
  pending: boolean;
}

/** Extract the reasons array from either the result or the error data. */
function reasonsOf(response: McpInterceptResponse): string[] {
  if (response.error?.data?.reasons) return response.error.data.reasons;
  if (response.result?.reasons) return response.result.reasons;
  return [];
}

function traceIdOf(response: McpInterceptResponse): string | null {
  return (
    response.error?.data?.trace_id ?? response.result?.trace_id ?? null
  );
}

/**
 * The verdict receipt's left rule accent: the focal artefact gets a 4px
 * rule in its verdict color, so ALLOWED / DENIED reads at a glance.
 */
const verdictAccent: Record<string, string> = {
  DENIED: "border-l-verdict-deny",
  ALLOWED: "border-l-verdict-allow",
  PASSTHROUGH: "border-l-hairline-strong",
};

/** Verdict of one policy test run against the live proxy. */
export function RuleTestResult({ response, error, pending }: RuleTestResultProps) {
  if (pending) {
    return (
      <div className="rounded-surface border border-hairline bg-paper-raised p-4 text-sm text-ink-500 shadow-lift">
        Running the tool call through the proxy policy engine…
      </div>
    );
  }

  if (error) {
    return (
      <div
        role="alert"
        className="rounded-surface border border-verdict-deny/30 bg-verdict-deny/10 p-4 text-sm text-verdict-deny"
      >
        <span className="font-medium">Request failed:</span> {error}
      </div>
    );
  }

  if (!response) {
    return (
      <div className="rounded-surface border border-hairline bg-paper-sunken/60 p-4 text-sm text-ink-500">
        No test run yet — compose a tool call and press “Run test”.
      </div>
    );
  }

  const reasons = reasonsOf(response);
  const traceId = traceIdOf(response);

  let verdict: { label: string; variant: "positive" | "danger" | "neutral" };
  let headline: string;
  if (response.error) {
    verdict = { label: "DENIED", variant: "danger" };
    headline = `Blocked by policy — JSON-RPC error ${response.error.code}: ${response.error.message}`;
  } else if (response.result?.passed_through) {
    verdict = { label: "PASSTHROUGH", variant: "neutral" };
    headline = "Non-tool method passed through without policy evaluation.";
  } else {
    verdict = { label: "ALLOWED", variant: "positive" };
    headline = "Tool call passed the policy engine.";
  }

  return (
    <div
      className={`overflow-hidden rounded-surface border border-hairline bg-paper-raised shadow-lift ${verdictAccent[verdict.label] ?? "border-l-hairline-strong"}`}
    >
      {/* The receipt header: verdict chip + headline. */}
      <div className="border-b border-hairline p-4 sm:p-5">
        <div className="flex flex-wrap items-center gap-3">
          <Badge variant={verdict.variant} size="lg">
            {verdict.label}
          </Badge>
        </div>
        <p className="nums mt-2.5 text-sm text-ink-700">{headline}</p>
      </div>

      {/* Ledger of matched policy reasons. */}
      <div className="border-b border-hairline p-4 sm:p-5">
        <div className="text-xs font-semibold uppercase tracking-wide text-ink-500">
          Reasons
        </div>
        {reasons.length > 0 ? (
          <ul className="mt-2 divide-y divide-hairline text-sm text-ink-700">
            {reasons.map((reason, index) => (
              <li key={index} className="py-2 leading-relaxed">
                <HighlightedText
                  text={reason}
                  terms={["denylist", "budget", "redaction", "secret", "policy"]}
                />
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-2 text-sm text-ink-500">
            The proxy returned no reasons for this verdict.
          </p>
        )}
      </div>

      {traceId && (
        <div className="border-b border-hairline p-4 text-sm text-ink-500 sm:p-5">
          Correlated trace id: <span className="id-chip">{traceId}</span>{" "}
          (see the flamegraph page)
        </div>
      )}

      {/* Raw response: contained scroll, never page-level overflow. */}
      <div className="p-4 sm:p-5">
        <details className="rounded-control border border-hairline bg-paper-sunken/60 px-3 py-2">
          <summary className="cursor-pointer text-xs font-semibold uppercase tracking-wide text-ink-500 transition-colors hover:text-ink">
            Raw JSON-RPC response
          </summary>
          <pre className="mt-2 max-h-96 overflow-auto font-mono text-xs leading-relaxed text-ink-700">
            {JSON.stringify(response, null, 2)}
          </pre>
        </details>
      </div>
    </div>
  );
}
