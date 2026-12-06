import { forwardRef, type ButtonHTMLAttributes } from "react";

import { cn } from "@/lib/utils";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

const variantClasses: Record<ButtonVariant, string> = {
  primary:
    "bg-teal-600 text-paper hover:bg-teal-700 active:bg-teal-800 disabled:bg-teal-600/50",
  secondary:
    "border border-hairline-strong bg-paper-raised text-ink hover:bg-paper-sunken active:bg-paper-sunken disabled:opacity-50",
  ghost:
    "text-ink-500 hover:bg-paper-sunken hover:text-ink active:bg-paper-sunken disabled:opacity-50",
  danger:
    "bg-verdict-deny text-paper hover:bg-verdict-deny/90 active:bg-verdict-deny disabled:bg-verdict-deny/50",
};

// Touch targets: md is 44px — the accessibility floor, not an accident.
const sizeClasses: Record<ButtonSize, string> = {
  sm: "h-9 px-3 text-sm",
  md: "h-11 px-4 text-sm",
  lg: "h-12 px-6 text-base",
};

/**
 * The button recipe as a class string, so links (and anything that must not
 * be a real <button>) can wear the exact same skin without nesting invalid
 * interactive HTML.
 */
export function buttonClasses(
  variant: ButtonVariant = "primary",
  size: ButtonSize = "md",
  className?: string,
): string {
  return cn(
    "inline-flex items-center justify-center gap-2 rounded-control font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-teal-600 focus-visible:ring-offset-2 focus-visible:ring-offset-paper",
    variantClasses[variant],
    sizeClasses[size],
    className,
  );
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(
  function Button(
    { className, variant = "primary", size = "md", type = "button", ...props },
    ref,
  ) {
    return (
      <button
        ref={ref}
        type={type}
        className={buttonClasses(variant, size, className)}
        {...props}
      />
    );
  },
);