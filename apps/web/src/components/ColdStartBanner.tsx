"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import { cn } from "@/lib/utils";
import { fetchProxyHealth, fetchReplayHealth } from "@/lib/api";

type ServiceStatus = "unknown" | "warm" | "cold" | "unreachable";

interface ServiceState {
  status: ServiceStatus;
  /** Latency of the last completed check, in ms. */
  latencyMs: number | null;
}

const INITIAL_STATE: ServiceState = { status: "unknown", latencyMs: null };

/** A response slower than this counts as "cold" even when it succeeds. */
const COLD_THRESHOLD_MS = 2000;
/** A health check that does not settle in this window counts as
 * "unreachable" — a hung check must never stall a page load. */
const HEALTH_TIMEOUT_MS = 5000;
const BASE_INTERVAL_MS = 5 * 60 * 1000;
const MAX_INTERVAL_MS = 30 * 60 * 1000;
const DISMISS_KEY = "tracevault_warmup_dismissed";

/** Color-blind-safe status glyph (shape first, color second). */
const STATUS_GLYPH: Record<ServiceStatus, string> = {
  unknown: "○",
  warm: "●",
  cold: "■",
  unreachable: "▲",
};

const STATUS_LABEL: Record<ServiceStatus, string> = {
  unknown: "checking",
  warm: "warm",
  cold: "cold",
  unreachable: "unreachable",
};

const STATUS_COLOR: Record<ServiceStatus, string> = {
  unknown: "text-slate-400",
  warm: "text-emerald-600",
  cold: "text-amber-600",
  unreachable: "text-red-600",
};

async function checkService(
  fetchHealth: () => Promise<unknown>,
): Promise<ServiceState> {
  const started = performance.now();
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      fetchHealth(),
      new Promise<never>((_, reject) => {
        timer = setTimeout(
          () => reject(new Error("health check timed out")),
          HEALTH_TIMEOUT_MS,
        );
      }),
    ]);
    const latencyMs = performance.now() - started;
    return {
      status: latencyMs > COLD_THRESHOLD_MS ? "cold" : "warm",
      latencyMs,
    };
  } catch {
    return { status: "unreachable", latencyMs: null };
  } finally {
    if (timer) clearTimeout(timer);
  }
}

/**
 * Free-tier warm-up banner: pings the proxy and replay /health endpoints so
 * free-tier hosts (Render/HF Spaces style) do not cold-start while the user
 * works. Recursive setTimeout with exponential backoff (5 min -> 30 min) on
 * consecutive failures, paused while the tab is hidden, and dismissible for
 * the browser session.
 */
export function ColdStartBanner() {
  const [proxy, setProxy] = useState<ServiceState>(INITIAL_STATE);
  const [replay, setReplay] = useState<ServiceState>(INITIAL_STATE);
  const [lastPingAt, setLastPingAt] = useState<number | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const failuresRef = useRef(0);

  // Session dismiss state is only known after mount (no SSR access).
  useEffect(() => {
    try {
      setDismissed(sessionStorage.getItem(DISMISS_KEY) === "1");
    } catch {
      setDismissed(false);
    }
  }, []);

  const ping = useCallback(async () => {
    const [proxyState, replayState] = await Promise.all([
      checkService(fetchProxyHealth),
      checkService(fetchReplayHealth),
    ]);
    setProxy(proxyState);
    setReplay(replayState);
    setLastPingAt(Date.now());
    if (
      proxyState.status === "unreachable" ||
      replayState.status === "unreachable"
    ) {
      failuresRef.current += 1;
    } else {
      failuresRef.current = 0;
    }
  }, []);

  useEffect(() => {
    if (dismissed) return;

    let timer: ReturnType<typeof setTimeout>;
    let cancelled = false;

    const schedule = () => {
      const backoff = Math.min(
        BASE_INTERVAL_MS * 2 ** failuresRef.current,
        MAX_INTERVAL_MS,
      );
      timer = setTimeout(async () => {
        if (cancelled || document.visibilityState === "hidden") {
          // Re-check soon; the visibilitychange handler re-arms the loop
          // when the tab becomes visible again.
          schedule();
          return;
        }
        await ping();
        schedule();
      }, backoff);
    };

    // First ping shortly after mount, then the recursive schedule.
    const initial = setTimeout(async () => {
      if (!cancelled) await ping();
      schedule();
    }, 1500);

    const onVisibility = () => {
      if (document.visibilityState !== "hidden") {
        void ping();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);

    return () => {
      cancelled = true;
      clearTimeout(initial);
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [dismissed, ping]);

  const handleDismiss = () => {
    try {
      sessionStorage.setItem(DISMISS_KEY, "1");
    } catch {
      // Storage unavailable (private mode) — hiding for this render is the
      // best we can do.
    }
    setDismissed(true);
  };

  if (dismissed) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      className="border-b border-slate-200 bg-slate-50 px-4 py-2 text-xs text-slate-600"
    >
      <div className="mx-auto flex max-w-5xl flex-wrap items-center gap-x-4 gap-y-1">
        <span className="font-medium text-slate-700">
          Free-tier warm-up (keeps Render/HF-style hosts awake)
        </span>
        <span>
          <span className={cn("mr-1", STATUS_COLOR[proxy.status])}>
            {STATUS_GLYPH[proxy.status]}
          </span>
          Proxy: {STATUS_LABEL[proxy.status]}
          {proxy.latencyMs !== null && ` (${Math.round(proxy.latencyMs)}ms)`}
        </span>
        <span>
          <span className={cn("mr-1", STATUS_COLOR[replay.status])}>
            {STATUS_GLYPH[replay.status]}
          </span>
          Replay: {STATUS_LABEL[replay.status]}
          {replay.latencyMs !== null && ` (${Math.round(replay.latencyMs)}ms)`}
        </span>
        {lastPingAt !== null && (
          <span className="text-slate-400">
            Last ping {new Date(lastPingAt).toLocaleTimeString()}
          </span>
        )}
        <span className="ml-auto flex items-center gap-2">
          <button
            type="button"
            className="rounded border border-slate-300 px-2 py-1 text-xs text-slate-600 hover:bg-white"
            onClick={() => void ping()}
          >
            Ping now
          </button>
          <button
            type="button"
            className="rounded border border-slate-300 px-2 py-1 text-xs text-slate-600 hover:bg-white"
            onClick={handleDismiss}
          >
            Dismiss
          </button>
        </span>
      </div>
    </div>
  );
}