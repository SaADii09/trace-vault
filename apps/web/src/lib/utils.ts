/** Small shared helpers for the TraceVault web UI. */

/**
 * Joins class names, skipping falsy entries.
 * Minimal stand-in for clsx/tailwind-merge (no extra dependency).
 */
export function cn(
  ...classes: Array<string | false | null | undefined>
): string {
  return classes.filter(Boolean).join(" ");
}

/** Formats milliseconds for UI display (sub-ms, ms, and seconds buckets). */
export function formatMs(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) {
    return "—";
  }
  if (ms < 1) {
    return `${(ms * 1000).toFixed(0)} µs`;
  }
  if (ms < 1000) {
    return `${ms.toFixed(ms < 10 ? 2 : 1)} ms`;
  }
  return `${(ms / 1000).toFixed(2)} s`;
}

/** Formats bytes into human-readable binary units (B, KiB, MiB, GiB, TiB). */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) {
    return "—";
  }
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  const units = ["KiB", "MiB", "GiB", "TiB"] as const;
  let value = bytes;
  let unit: (typeof units)[number] = "KiB";
  for (const nextUnit of units) {
    if (value < 1024) {
      break;
    }
    value /= 1024;
    unit = nextUnit;
  }
  return `${value.toFixed(value < 10 ? 2 : 1)} ${unit}`;
}
