import { Card, CardContent } from "@/components/ui/Card";
import { cn } from "@/lib/utils";

export type MetricCardTone = "default" | "positive" | "warning";

export interface MetricCardProps {
  label: string;
  value: string;
  hint?: string;
  tone?: MetricCardTone;
}

// Verdict-toned values on hairline paper: Rust reads "allow" (archive-teal),
// Python reads "warn" (amber), neutral stays ink.
const toneClasses: Record<MetricCardTone, string> = {
  default: "text-ink",
  positive: "text-verdict-allow",
  warning: "text-verdict-warn",
};

/** Compact single-metric card used on the benchmark dashboard. */
export function MetricCard({
  label,
  value,
  hint,
  tone = "default",
}: MetricCardProps) {
  return (
    <Card>
      <CardContent className="p-4">
        <p className="text-xs font-medium uppercase tracking-wide text-ink-500">
          {label}
        </p>
        {/* Tabular mono figures: the receipt's number never shifts width. */}
        <p
          className={cn(
            "nums mt-1.5 font-mono text-2xl font-semibold tracking-tight",
            toneClasses[tone],
          )}
        >
          {value}
        </p>
        {hint ? <p className="mt-1 text-xs text-ink-500">{hint}</p> : null}
      </CardContent>
    </Card>
  );
}
