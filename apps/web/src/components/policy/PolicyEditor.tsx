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
        <CardContent className="space-y-3 text-sm">
          {policiesError ? (
            <div
              role="alert"
              className="rounded border border-red-200 bg-red-50 p-3 text-red-800"
            >
              <span className="font-medium">Failed to load policies:</span>{" "}
              {policiesError}
            </div>
          ) : !policies ? (
            <p className="text-slate-500">Loading policy engine state…</p>
          ) : (
            <dl className="space-y-2">
              <div className="flex justify-between">
                <dt className="text-slate-500">Build step</dt>
                <dd className="font-mono text-slate-700">{policies.step}</dd>
              </div>
              <div className="flex justify-between">
                <dt className="text-slate-500">Scanner patterns</dt>
                <dd className="text-slate-700">
                  {policies.redaction.scanner_patterns}{" "}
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
              <div className="flex justify-between">
                <dt className="text-slate-500">Denylist rules</dt>
                <dd className="text-slate-700">
                  shell {policies.denylist.shell_rules} · sql{" "}
                  {policies.denylist.sql_rules} · tool-call{" "}
                  {policies.denylist.tool_call_rules}
                </dd>
              </div>
              <div className="flex justify-between">
                <dt className="text-slate-500">Tenant budget</dt>
                <dd className="text-slate-700">
                  {policies.budget.default_tenant_consumed_microcents} /{" "}
                  {policies.budget.limit_microcents} µc consumed
                </dd>
              </div>
              <div className="flex justify-between">
                <dt className="text-slate-500">Trace store</dt>
                <dd className="text-slate-700">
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
                <span className="font-medium text-slate-700">
                  JSON-RPC method
                </span>
                <input
                  className="mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  value={method}
                  onChange={(e) => setMethod(e.target.value)}
                />
              </label>
              <label className="block text-sm">
                <span className="font-medium text-slate-700">Tenant</span>
                <input
                  className="mt-1 w-full rounded-md border border-slate-300 px-3 py-2 text-sm"
                  value={tenant}
                  onChange={(e) => setTenant(e.target.value)}
                  placeholder="default"
                />
              </label>
            </div>

            <label className="block text-sm">
              <span className="font-medium text-slate-700">
                Params (JSON)
              </span>
              <textarea
                className="mt-1 h-40 w-full rounded-md border border-slate-300 p-3 font-mono text-xs"
                value={paramsText}
                onChange={(e) => setParamsText(e.target.value)}
                spellCheck={false}
              />
            </label>
            {paramsError && (
              <p role="alert" className="text-sm text-red-700">
                {paramsError}
              </p>
            )}

            <button
              type="submit"
              disabled={pending}
              className="rounded-md bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {pending ? "Running…" : "Run test"}
            </button>
          </form>
        </CardContent>
      </Card>
    </div>
  );
}