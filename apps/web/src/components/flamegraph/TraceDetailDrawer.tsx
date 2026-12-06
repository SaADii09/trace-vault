"use client";

import { useEffect, useRef, useState, type ReactNode } from "react";

import type { Trace } from "@/types";

export interface TraceDetailDrawerProps {
  /** The selected span's id, or null when no span is selected. */
  selectedId: string | null;
  /** Full trace detail (domain model) the selected span belongs to. */
  trace: Trace | null;
  /** Callback when the drawer should close. */
  onClose: () => void;
}

/**
 * Right-hand drawer showing the selected span's full JSON (formatted).
 *
 * Contract note: the Rust proxy exposes only `GET /v1/traces` (a list of
 * TraceRecord, which carries tracevault_meta) — there is no span-level
 * detail endpoint, so the span/tool-call domain model (`Trace`) is
 * UI-side data supplied by the caller.
 *
 * Keyboard accessible: Escape closes the drawer; focus moves in on open.
 */
export function TraceDetailDrawer({
  selectedId,
  trace,
  onClose,
}: TraceDetailDrawerProps) {
  const [open, setOpen] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);

  const span = trace?.spans.find((s) => s.id === selectedId) ?? null;

  // Open/close follows selection: a span id opens the drawer, closing the
  // selection (null) closes it.
  useEffect(() => {
    setOpen(selectedId !== null);
  }, [selectedId]);

  // Move focus into the drawer when it opens (keyboard users must not be
  // stranded behind the overlay).
  useEffect(() => {
    if (open) panelRef.current?.focus();
  }, [open]);

  // Close on Escape key
  useEffect(() => {
    if (!open) return;
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setOpen(false);
        onClose();
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const spanJson = span
    ? JSON.stringify(
        {
          id: span.id,
          name: span.name,
          parentId: span.parentId,
          startMs: span.startMs,
          durationMs: span.durationMs,
          status: span.status,
        },
        null,
        2,
      )
    : null;

  let content: ReactNode;
  if (span && spanJson) {
    content = (
      <div className="space-y-5">
        <div>
          <div className="text-xs font-medium uppercase tracking-wide text-ink-500">
            Duration
          </div>
          <div className="nums mt-1 font-mono text-sm text-ink">
            {span.durationMs} ms (starts at {span.startMs} ms)
          </div>
        </div>
        <div>
          <div className="text-xs font-medium uppercase tracking-wide text-ink-500">
            Status
          </div>
          <div
            className={
              span.status === "error"
                ? "mt-1 font-mono text-sm font-medium text-verdict-deny"
                : "mt-1 font-mono text-sm font-medium text-verdict-allow"
            }
          >
            {span.status}
          </div>
        </div>
        <div>
          <div className="text-xs font-medium uppercase tracking-wide text-ink-500">
            Span JSON
          </div>
          {/* The raw receipt, filed on ink: the vault's own surface for
              unedited machine truth. */}
          <pre className="mt-2 max-h-96 overflow-auto rounded-control bg-ink p-3 font-mono text-xs leading-relaxed text-paper">
            {spanJson}
          </pre>
        </div>
      </div>
    );
  } else {
    content = <p className="text-ink-500">No span selected.</p>;
  }

  return (
    <div
      className="fixed inset-0 z-50 bg-ink/40 animate-fade-rise"
      onClick={() => {
        setOpen(false);
        onClose();
      }}
    >
      <div
        ref={panelRef}
        tabIndex={-1}
        className="fixed right-0 top-0 h-screen w-80 max-w-[92vw] overflow-y-auto border-l border-hairline-strong bg-paper-raised shadow-pop outline-none"
        role="dialog"
        aria-modal="true"
        aria-labelledby="drawer-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-hairline px-4 py-3">
          <h3
            id="drawer-title"
            className="font-display text-lg font-semibold text-ink"
          >
            {span ? `Span: ${span.name}` : "Trace Details"}
          </h3>
          <button
            type="button"
            className="inline-flex h-11 w-11 items-center justify-center rounded-control text-ink-500 transition-colors hover:bg-paper-sunken hover:text-ink"
            onClick={() => {
              setOpen(false);
              onClose();
            }}
            aria-label="Close drawer"
          >
            ×
          </button>
        </div>

        <div className="p-4">{content}</div>
      </div>
    </div>
  );
}