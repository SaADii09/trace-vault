"use client";

import { useEffect, useState, type ReactNode } from "react";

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
 * Keyboard accessible: Escape closes the drawer.
 */
export function TraceDetailDrawer({
  selectedId,
  trace,
  onClose,
}: TraceDetailDrawerProps) {
  const [open, setOpen] = useState(false);

  const span = trace?.spans.find((s) => s.id === selectedId) ?? null;

  // Open/close follows selection: a span id opens the drawer, closing the
  // selection (null) closes it.
  useEffect(() => {
    setOpen(selectedId !== null);
  }, [selectedId]);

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
      <div className="space-y-4">
        <div>
          <div className="text-xs font-medium uppercase tracking-wide text-slate-400">
            Duration
          </div>
          <div className="mt-1 text-sm text-slate-700">
            {span.durationMs} ms (starts at {span.startMs} ms)
          </div>
        </div>
        <div>
          <div className="text-xs font-medium uppercase tracking-wide text-slate-400">
            Status
          </div>
          <div
            className={
              span.status === "error"
                ? "mt-1 text-sm font-medium text-red-600"
                : "mt-1 text-sm font-medium text-emerald-600"
            }
          >
            {span.status}
          </div>
        </div>
        <div>
          <div className="text-xs font-medium uppercase tracking-wide text-slate-400">
            Span JSON
          </div>
          <pre className="mt-1 max-h-96 overflow-auto rounded bg-slate-100 p-3 text-xs text-slate-600">
            {spanJson}
          </pre>
        </div>
      </div>
    );
  } else {
    content = <p className="text-slate-500">No span selected.</p>;
  }

  return (
    <div
      className="fixed inset-0 z-50 bg-black/40"
      onClick={() => {
        setOpen(false);
        onClose();
      }}
    >
      <div
        className="fixed right-0 top-0 h-screen w-80 max-w-sm border-l border-slate-200 bg-white shadow-2xl"
        role="dialog"
        aria-modal="true"
        aria-labelledby="drawer-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-4 py-3">
          <h3 id="drawer-title" className="text-lg font-semibold text-slate-900">
            {span ? `Span: ${span.name}` : "Trace Details"}
          </h3>
          <button
            type="button"
            className="rounded p-1 text-slate-500 hover:bg-slate-100 hover:text-slate-700"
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