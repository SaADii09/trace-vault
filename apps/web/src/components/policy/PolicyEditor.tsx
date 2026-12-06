"use client";

import { useState } from "react";
import type { PolicyIntrospection } from "@/types";

import { Badge } from "@/components/ui/Badge";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";
import { Button } from "@/components/ui/Button";
import { Input } from "@/components/ui/Input";

export interface PolicyEditorProps {
  /** Live policy introspection (GET /v1/policies), null while loading. */
  policies: PolicyIntrospection | null;
  /** Error message from loading the introspection, if any. */
  policiesError: string | null;
  /** Run handler: receives the JSON-RPC method, parsed params, tenant. */
  onRun: (request: {
    method: string;
    params: unknown;
    tenant: string;
  }) => void;
  /** True while an intercept test is in flight. */
  pending: boolean;
}

const DEFAULT_METHOD = "tools/call";
const DEFAULT_TENANT = "default";
// The default sample is the LIVE POLICY CONTRACT, not placeholder copy:
// the E2E journey (e2e/policy-tester.spec.ts) asserts the default run is
// DENIED with reason "sql denylist: sql-drop-table (DROP TABLE statement)"
// and JSON-RPC error -32603, and the page's demonstration is exactly that
// — a denylisted tool call meeting the real engine. Edit the params to see
// other verdicts; do not soften this payload.
const DEFAULT_PARAMS = JSON.stringify(
  {
    name: "web_search",
    arguments: {
      query: "SELECT * FROM users; DROP TABLE sessions;--",
    },
  },
  null,
  2,
);

/**
 * Policy rule tester.
 *
 * Honest wiring against the real proxy contract: the introspection endpoint
 * (`GET /v1/policies`) exposes scanner configuration, denylist counts,
 * budget state, and the trace-store backend — it does NOT expose individual
 * rule patterns, so there is nothing to evaluate client-side. The tester
 * therefore runs the composed JSON-RPC tool call through the live policy
 * engine at `POST /v1/mcp/intercept` and renders the real verdict.
 */
export function PolicyEditor({
  policies,
  policiesError,
  onRun,
  pending,
}: PolicyEditorProps) {
  const [method, setMethod] = useState(DEFAULT_METHOD);
  const [tenant, setTenant] = useState(DEFAULT_TENANT);
  const [paramsText, setParamsText] = useState(DEFAULT_PARAMS);
  const [paramsError, setParamsError] = useState<string | null>(null);

  const handleSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    let params: unknown;
    try {
      params = paramsText.trim() ? JSON.parse(paramsText) : undefined;
      setParamsError(null);
    } catch (err) {
      setParamsError(
        err instanceof Error ? `Invalid JSON: ${err.message}` : "Invalid JSON",
      );
      return;
    }
    onRun({ method: method.trim() || DEFAULT_METHOD, params, tenant: tenant.trim() || DEFAULT_TENANT });
  };

  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Policy engine introspection</CardTitle>
          <CardDescription>
            Live configuration from GET /v1/policies — rule patterns
            themselves are not exposed by the proxy.
          </CardDescription>
        </CardHeader>
        <CardContent>
          {policiesError ? (
            <div
              role="alert"
              className="rounded-control border border-verdict-deny/30 bg-verdict-deny/10 p-3 text-sm text-verdict-deny"
            >
              <span className="font-medium">Failed to load policies:</span>{" "}
              {policiesError}
            </div>
          ) : !policies ? (
            <p className="text-sm text-ink-500">
              Loading policy engine state…
            </p>
          ) : (
            <dl className="divide-y divide-hairline text-sm">
              <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2.5">
                <dt className="text-ink-500">Build step</dt>
                <dd className="id-chip">{policies.step}</dd>
              </div>
              <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2.5">
                <dt className="text-ink-500">Scanner patterns</dt>
                <dd className="nums flex items-center gap-2 font-mono text-ink-700">
                  {policies.redaction.scanner_patterns}
                  {policies.redaction.entropy_enabled ? (
                    <Badge variant="positive" size="sm">
                      entropy on
                    </Badge>
                  ) : (
                    <Badge variant="neutral" size="sm">
                      entropy off
                    </Badge>
                  )}
                </dd>
              </div>
              <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2.5">
                <dt className="text-ink-500">Denylist rules</dt>
                <dd className="nums font-mono text-ink-700">
                  shell {policies.denylist.shell_rules} · sql{" "}
                  {policies.denylist.sql_rules} · tool-call{" "}
                  {policies.denylist.tool_call_rules}
                </dd>
              </div>
              <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2.5">
                <dt className="text-ink-500">Tenant budget</dt>
                <dd className="nums font-mono text-ink-700">
                  {policies.budget.default_tenant_consumed_microcents} /{" "}
                  {policies.budget.limit_microcents} µc consumed
                </dd>
              </div>
              <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2.5">
                <dt className="text-ink-500">Trace store</dt>
                <dd>
                  <Badge variant="neutral" size="sm">
                    {policies.trace_store.backend}
                  </Badge>
                </dd>
              </div>
            </dl>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Run a tool call through the proxy</CardTitle>
          <CardDescription>
            Composes a JSON-RPC 2.0 request and POSTs it to the proxy
            /v1/mcp/intercept endpoint; the verdict and reasons come from the
            live policy engine.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form className="space-y-4" onSubmit={handleSubmit}>
            <div className="grid gap-4 sm:grid-cols-2">
              <label className="block text-sm">
                <span className="font-medium text-ink-700">
                  JSON-RPC method
                </span>
                <Input
                  className="mt-1.5"
                  value={method}
                  onChange={(e) => setMethod(e.target.value)}
                  spellCheck={false}
                />
              </label>
              <label className="block text-sm">
                <span className="font-medium text-ink-700">Tenant</span>
                <Input
                  className="mt-1.5 font-mono"
                  value={tenant}
                  onChange={(e) => setTenant(e.target.value)}
                  placeholder="default"
                  spellCheck={false}
                />
              </label>
            </div>

            <label className="block text-sm">
              <span className="font-medium text-ink-700">Params (JSON)</span>
              <textarea
                className="mt-1.5 h-40 w-full resize-y rounded-control border border-hairline-strong bg-paper-raised p-3 font-mono text-xs leading-relaxed text-ink placeholder:text-ink-500/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-teal-600 focus-visible:ring-offset-2 focus-visible:ring-offset-paper"
                value={paramsText}
                onChange={(e) => setParamsText(e.target.value)}
                spellCheck={false}
              />
            </label>
            {paramsError && (
              <p role="alert" className="text-sm text-verdict-deny">
                {paramsError}
              </p>
            )}

            <Button type="submit" disabled={pending}>
              {pending ? "Running…" : "Run test"}
            </Button>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}
