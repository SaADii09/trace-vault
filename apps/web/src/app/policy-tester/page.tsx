import type { Metadata } from "next";

import { PolicyEditor } from "@/components/policy/PolicyEditor";
import { RuleTestResult } from "@/components/policy/RuleTestResult";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";

export const metadata: Metadata = {
  title: "Policy Rule Tester",
};

export default function PolicyTesterPage() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 px-4 py-10">
      <header>
        <h1 className="text-3xl font-bold text-slate-900">Policy Rule Tester</h1>
        <p className="mt-2 text-slate-600">
          Evaluate redaction, shell/SQL denylist, and token budget rules against
          sample text (POST /v1/policies/test).
        </p>
      </header>
      <PolicyEditor
        policies={null}
        policiesError={null}
        pending={false}
        onRun={() => {}}
      />
      <RuleTestResult response={null} error={null} pending={false} />
      <Card>
        <CardHeader>
          <CardTitle>Planned in Step 6</CardTitle>
          <CardDescription>
            Load policies from NEXT_PUBLIC_PROXY_URL, edit rules in
            PolicyEditor, and render outcomes with RuleTestResult.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="list-inside list-disc text-sm text-slate-600">
            <li>Secret redaction: regex and entropy detection for keys, PEM blocks, and .env payloads.</li>
            <li>Shell and SQL denylist rules with visible match reasons.</li>
            <li>Integer token budget display in micro-cents (no floats).</li>
          </ul>
        </CardContent>
      </Card>
    </div>
  );
}
