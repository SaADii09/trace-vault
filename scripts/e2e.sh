#!/usr/bin/env bash
# TraceVault E2E entry point (Step 7), shaped by the shared-browser-cache
# directive posted on projects-hub (msg_feb68a2c):
#
#   1. Always use the shared cache
#      (PLAYWRIGHT_BROWSERS_PATH=%LOCALAPPDATA%\ms-playwright) and keep an
#      idempotent check in the E2E scripts so `playwright install` is
#      skipped when the binaries already exist.
#   2. Never use incomplete/half-extracted browser folders.
#
# How TraceVault satisfies the rules:
#   * apps/web/playwright.config.ts drives this machine's installed Google
#     Chrome via channel "chrome" (this environment's Playwright registry
#     downloads kept stalling mid-extraction and leaving a stale
#     __dirlock behind), so the default run needs NO cache entry at all.
#   * This script still guards the bundled-chromium path
#     (TV_E2E_CHANNEL=chromium): the pinned @playwright/test 1.65.2
#     resolves to revision chromium-1255, which is present in the shared
#     cache (the old 1.48.0 pin resolved chromium-1140, which was NOT —
#     that was the Stage-1 blocking defect fixed in the design pass). The
#     completeness check is keyed to that exact revision folder, not to
#     folder presence. The check requires the real chrome.exe AND the
#     INSTALLATION_COMPLETE marker, so a half-extracted folder can never
#     pass.
#
# Usage:
#   bash scripts/e2e.sh                       # default: system Chrome, zero downloads
#   TV_E2E_CHANNEL=chromium bash scripts/e2e.sh
#                                             # bundled chromium-1255 from the shared cache
#   bash scripts/e2e.sh --headed -g "home"    # extra args are passed to playwright test
#
# The suite needs the live stack: playwright.config.ts starts
# scripts/dev.sh itself (proxy :8080, replay :8000, web :3000) and reuses
# an already-running one, so no separate bootstep is required here.

set -euo pipefail

cd "$(dirname "$0")/.."

WEB_DIR="apps/web"
PINNED_REVISION="chromium-1255" # @playwright/test 1.65.2 -> chromium-1255 (in the shared cache)

# Rule 1: the shared cache is the only cache we ever touch.
if [ -z "${PLAYWRIGHT_BROWSERS_PATH:-}" ]; then
  if [ -n "${LOCALAPPDATA:-}" ]; then
    export PLAYWRIGHT_BROWSERS_PATH="$LOCALAPPDATA/ms-playwright"
    echo "[e2e] using shared browser cache: $PLAYWRIGHT_BROWSERS_PATH"
  else
    echo "[e2e] LOCALAPPDATA is unset; keeping the default Playwright cache location"
  fi
else
  echo "[e2e] PLAYWRIGHT_BROWSERS_PATH already set: $PLAYWRIGHT_BROWSERS_PATH"
fi

# A folder counts as installed only when the binary AND the completion
# marker are present; a half-extracted folder (stale __dirlock, 0.2 KB of
# files) must never pass — directive rule 2.
bundled_chromium_ready() {
  local dir="$PLAYWRIGHT_BROWSERS_PATH/$PINNED_REVISION"
  [ -x "$dir/chrome-win64/chrome.exe" ] || [ -x "$dir/chrome-linux/chrome" ] || return 1
  if [ -f "$dir/INSTALLATION_COMPLETE" ]; then
    return 0
  fi
  # Some Playwright builds write the marker beside the browser binary.
  [ -f "$dir/chrome-win64/INSTALLATION_COMPLETE" ] && return 0
  return 1
}

system_chrome_ready() {
  # Plain strings only: a backslash-escaped "(" inside a parameter
  # expansion (e.g. "${VAR:-\(x86\)}") confuses bash's quote tracking.
  local candidates=(
    "${PROGRAMFILES:-}/Google/Chrome/Application/chrome.exe"
    "/c/Program Files (x86)/Google/Chrome/Application/chrome.exe"
    "${LOCALAPPDATA:-}/Google/Chrome/Application/chrome.exe"
  )
  local candidate
  for candidate in "${candidates[@]}"; do
    if [ -f "$candidate" ]; then
      echo "[e2e] system Chrome found: $candidate"
      return 0
    fi
  done
  return 1
}

if [ "${TV_E2E_CHANNEL:-chrome}" = "chromium" ]; then
  # Bundled-chromium path: skip the install when the pinned revision is
  # genuinely complete, otherwise install it once (idempotently).
  if bundled_chromium_ready; then
    echo "[e2e] $PINNED_REVISION present and complete in the shared cache; skipping 'playwright install'"
  else
    echo "[e2e] $PINNED_REVISION is not complete in the shared cache; installing once (this is the only permitted download)"
    (cd "$WEB_DIR" && npx playwright install chromium)
  fi
  export TV_E2E_CHANNEL="chromium"
else
  # Default path: the installed Google Chrome. Prove the driver exists so
  # the run can never fall back to a half-downloaded browser.
  if system_chrome_ready; then
    echo "[e2e] driving the system Chrome via channel \"chrome\"; zero browser downloads needed"
  else
    echo "[e2e] ERROR: the system Google Chrome was not found, and this config's channel is \"chrome\"." >&2
    echo "[e2e] Install Chrome, or run with the bundled chromium from the shared cache:" >&2
    echo "[e2e]   TV_E2E_CHANNEL=chromium bash scripts/e2e.sh" >&2
    exit 1
  fi
  export TV_E2E_CHANNEL="chrome"
fi

cd "$WEB_DIR"
# shellcheck disable=SC2086
exec npx playwright test "$@"