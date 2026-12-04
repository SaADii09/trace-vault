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

/** Verdict of one policy test run against the live proxy. */
export function RuleTestResult({ response, error, pending }: RuleTestResultProps) {
  if (pending) {
    return (
      <div className="rounded-lg border border-slate-200 p-4 text-sm text-slate-500">
        Running the tool call through the proxy policy engine…
      </div>
    );
  }

  if (error) {
    return (
      <div
        role="alert"
        className="rounded-lg border border-red-200 bg-red-50 p-4 text-sm text-red-800"
      >
        <span className="font-medium">Request failed:</span> {error}
      </div>
    );
  }

  if (!response) {
    return (
      <div className="rounded-lg border border-slate-200 p-4 text-sm text-slate-500">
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
    <div className="space-y-3 rounded-lg border border-slate-200 p-4">
      <div className="flex items-center gap-3">
        <Badge variant={verdict.variant}>{verdict.label}</Badge>
        <span className="text-sm text-slate-700">{headline}</span>
      </div>

      <div>
        <div className="text-xs font-medium uppercase tracking-wide text-slate-400">
          Reasons
        </div>
        {reasons.length > 0 ? (
          <ul className="mt-1 list-inside list-disc text-sm text-slate-600">
            {reasons.map((reason, index) => (
              <li key={index}>
                <HighlightedText
                  text={reason}
                  terms={["denylist", "budget", "redaction", "secret", "policy"]}
                />
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-1 text-sm text-slate-500">
            The proxy returned no reasons for this verdict.
          </p>
        )}
      </div>

      {traceId && (
        <div className="text-xs text-slate-500">
          Correlated trace id:{" "}
          <span className="font-mono text-slate-700">{traceId}</span> (see
          the flamegraph page)
        </div>
      )}

      <details className="rounded bg-slate-50 p-2">
        <summary className="cursor-pointer text-xs font-medium text-slate-600">
          Raw JSON-RPC response
        </summary>
        <pre className="mt-2 overflow-auto text-xs text-slate-500">
          {JSON.stringify(response, null, 2)}
        </pre>
      </details>
    </div>
  );
}