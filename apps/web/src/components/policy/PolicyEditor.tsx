"use client";

import { useState } from "react";

import type { Policy } from "@/types";

import { Button } from "@/components/ui/Button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";
import { Input } from "@/components/ui/Input";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/Table";

export interface PolicyEditorProps {
  policy: Policy | null;
  /** Called with the sample text when the Run test button is pressed. */
  onRunTest?: (sample: string) => void;
}

/**
 * Policy Rule Tester editor.
 * Step 1 stub: renders a placeholder without a policy, and a read-only rule
 * table plus sample-input row once a policy is provided. Step 6 will wire
 * editing and live rule evaluation against /v1/policies/test.
 */
export function PolicyEditor({ policy, onRunTest }: PolicyEditorProps) {
  const [sample, setSample] = useState("");

  if (!policy) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>No policy loaded</CardTitle>
          <CardDescription>
            Step 6 will wire this editor to the proxy policy store at
            /v1/policies.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex h-40 items-center justify-center rounded-md border border-dashed border-slate-300 text-sm text-slate-500">
            Policy editor placeholder (Step 6)
          </div>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>
          Policy {policy.id} (v{policy.version})
        </CardTitle>
        <CardDescription>
          Token budget {policy.tokenBudgetMicrocents} micro-cents —{" "}
          {policy.rules.length} rules
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Kind</TableHead>
              <TableHead>Pattern</TableHead>
              <TableHead>Enabled</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {policy.rules.map((rule) => (
              <TableRow key={rule.id}>
                <TableCell>{rule.kind}</TableCell>
                <TableCell className="font-mono text-xs">
                  {rule.pattern}
                </TableCell>
                <TableCell>{rule.enabled ? "yes" : "no"}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
        <div className="flex items-center gap-2">
          <Input
            value={sample}
            placeholder="Sample text to test against the rules (Step 6)"
            onChange={(event) => setSample(event.target.value)}
          />
          <Button onClick={() => onRunTest?.(sample)}>Run test</Button>
        </div>
      </CardContent>
    </Card>
  );
}
