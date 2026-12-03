import type { RuleTestResult as RuleTestResultData } from "@/types";

import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/Card";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/Table";

export interface RuleTestResultProps {
  results: RuleTestResultData[];
}

/**
 * Rendered outcome of one policy rule test batch.
 * Step 1 stub: placeholder list when empty; simple results table otherwise.
 */
export function RuleTestResult({ results }: RuleTestResultProps) {
  if (results.length === 0) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Rule test results</CardTitle>
          <CardDescription>
            Step 6 will evaluate sample text against each policy rule.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex h-24 items-center justify-center rounded-md border border-dashed border-slate-300 text-sm text-slate-500">
            Rule test results placeholder (Step 6)
          </div>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Rule test results</CardTitle>
        <CardDescription>{results.length} rule(s) evaluated</CardDescription>
      </CardHeader>
      <CardContent>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Rule</TableHead>
              <TableHead>Matched</TableHead>
              <TableHead>Redacted</TableHead>
              <TableHead>Reason</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {results.map((result) => (
              <TableRow key={result.ruleId}>
                <TableCell>{result.ruleId}</TableCell>
                <TableCell>{result.matched ? "yes" : "no"}</TableCell>
                <TableCell className="font-mono text-xs">
                  {result.redactedText ?? "—"}
                </TableCell>
                <TableCell>{result.reason}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  );
}
