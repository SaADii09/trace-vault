"use client";

import { useCallback, useEffect, useState } from "react";
import type { McpInterceptResponse, PolicyIntrospection } from "@/types";

import { PolicyEditor } from "@/components/policy/PolicyEditor";
import { RuleTestResult } from "@/components/policy/RuleTestResult";
import { fetchPolicies, postMcpIntercept } from "@/lib/api";

export default function PolicyTesterPage() {
  const [policies, setPolicies] = useState<PolicyIntrospection | null>(null);
  const [policiesError, setPoliciesError] = useState<string | null>(null);
  const [response, setResponse] = useState<McpInterceptResponse | null>(null);
  const [testError, setTestError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  useEffect(() => {
    let cancelled = false;
    fetchPolicies()
      .then((result) => {
        if (!cancelled) setPolicies(result);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setPoliciesError(
            err instanceof Error ? err.message : "Failed to load policies",
          );
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const handleRun = useCallback(
    async (request: { method: string; params: unknown; tenant: string }) => {
      setPending(true);
      setTestError(null);
      try {
        const result = await postMcpIntercept(
          { method: request.method, params: request.params },
          request.tenant,
        );
        setResponse(result);
      } catch (err: unknown) {
        setResponse(null);
        setTestError(
          err instanceof Error ? err.message : "Intercept request failed",
        );
      } finally {
        setPending(false);
      }
    },
    [],
  );

  return (
    <div className="mx-auto max-w-7xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">Policy Rule Tester</h1>
        <p className="mt-2 text-slate-600">
          Runs a composed JSON-RPC tool call through the proxy&rsquo;s live
          policy engine (POST /v1/mcp/intercept) and shows the verdict with
          the policy reasons — redaction, shell/SQL denylist, and token budget
          rules all evaluated server-side.
        </p>
      </header>

      <PolicyEditor
        policies={policies}
        policiesError={policiesError}
        onRun={handleRun}
        pending={pending}
      />

      <section aria-labelledby="verdict-heading" className="space-y-2">
        <h2
          id="verdict-heading"
          className="text-lg font-semibold text-slate-900"
        >
          Verdict
        </h2>
        <RuleTestResult
          response={response}
          error={testError}
          pending={pending}
        />
      </section>
    </div>
  );
}