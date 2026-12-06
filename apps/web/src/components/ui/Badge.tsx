import { forwardRef, type HTMLAttributes } from "react";

import { cn } from "@/lib/utils";

export type BadgeVariant =
  | "neutral"
  | "positive"
  | "warning"
  | "danger"
  | "info";
export type BadgeSize = "sm" | "md" | "lg";

export interface BadgeProps extends HTMLAttributes<HTMLSpanElement> {
  variant?: BadgeVariant;
  size?: BadgeSize;
}

// Ledger chips: hairline border + tinted surface + AA-verified ink.
const variantClasses: Record<BadgeVariant, string> = {
  neutral: "border-hairline-strong bg-paper-sunken text-ink-500",
  positive: "border-teal-200 bg-teal-50 text-teal-800",
  warning: "border-verdict-warn/30 bg-verdict-warn/10 text-verdict-warn",
  danger: "border-verdict-deny/30 bg-verdict-deny/10 text-verdict-deny",
  info: "border-verdict-info/30 bg-verdict-info/10 text-verdict-info",
};

const sizeClasses: Record<BadgeSize, string> = {
  sm: "h-6 px-2 text-xs",
  md: "h-7 px-2.5 text-sm",
  lg: "h-9 px-3 text-base",
};

export const Badge = forwardRef<HTMLSpanElement, BadgeProps>(
  function Badge(
    { className, variant = "neutral", size = "md", ...props },
    ref,
  ) {
    return (
      <span
        ref={ref}
        className={cn(
          "inline-flex items-center gap-1.5 rounded-full border font-medium",
          variantClasses[variant],
          sizeClasses[size],
          className,
        )}
        {...props}
      />
    );
  },
);