import {
  Card,
  CardContent,
} from "@/components/ui/Card";
import { cn } from "@/lib/utils";

export type MetricCardTone = "default" | "positive" | "warning";

export interface MetricCardProps {
  label: string;
  value: string;
  hint?: string;
  tone?: MetricCardTone;
}

const toneClasses: Record<MetricCardTone, string> = {
  default: "text-slate-900",
  positive: "text-emerald-600",
  warning: "text-amber-600",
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
        <p className="text-xs font-medium uppercase tracking-wide text-slate-500">
          {label}
        </p>
        <p className={cn("mt-1 text-2xl font-semibold", toneClasses[tone])}>
          {value}
        </p>
        {hint ? <p className="mt-1 text-xs text-slate-500">{hint}</p> : null}
      </CardContent>
    </Card>
  );
}
