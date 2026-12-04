import { forwardRef, type HTMLAttributes } from "react";

import { cn } from "@/lib/utils";

export type BadgeVariant = "neutral" | "positive" | "warning" | "danger";
export type BadgeSize = "sm" | "md" | "lg";

const variantClasses: Record<BadgeVariant, string> = {
  neutral: "bg-slate-100 text-slate-600",
  positive: "bg-green-100 text-green-800",
  warning: "bg-yellow-100 text-yellow-800",
  danger: "bg-red-100 text-red-800",
};

const sizeClasses: Record<BadgeSize, string> = {
  sm: "h-6 px-2 text-xs",
  md: "h-8 px-3 text-sm",
  lg: "h-10 px-4 text-base",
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
          "inline-flex items-center rounded-md border px-2 py-1.5 text-sm font-medium",
          variantClasses[variant],
          sizeClasses[size],
          className,
        )}
        {...props}
      />
    );
  },
);

export interface BadgeProps extends HTMLAttributes<HTMLSpanElement> {
  variant?: BadgeVariant;
  size?: BadgeSize;
}