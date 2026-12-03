#!/usr/bin/env bash
# TraceVault - start all three services concurrently for local development.
#
# Windows note: bash (Git Bash or WSL) is REQUIRED; from PowerShell run:
#   bash scripts/dev.sh
#
# Services started (each as a background job; stdout+stderr -> logs/):
#   1. proxy  : services/proxy-rs  : env CHRONOS_MOCK_UPSTREAM=true PROXY_PORT=8080 RUST_LOG=info cargo run
#   2. replay : services/replay-py : python -m uvicorn app.main:app --host 0.0.0.0 --port 8000
#   3. web    : apps/web           : env PORT=3000 npm run dev
#
# - The repo-root .env is sourced first when present (set -a ... set +a) so
#   PROXY_PORT / REPLAY_PORT / WEB_PORT / CHRONOS_MOCK_UPSTREAM / RUST_LOG
#   flow through; the values shown above are the fallback defaults.
# - A trap on EXIT/INT/TERM kills all three child processes (Ctrl+C stops
#   everything). On Windows the direct children are killed reliably; a
#   grandchild spawned by `cargo run` may occasionally need manual cleanup.
# - The web service runs plain `npm run dev` (next dev) and NEVER
#   `next dev --turbo` (Next.js 14.2 + Node 26 compatibility; see the plan).
#
# Usage:
#   bash scripts/dev.sh            # start everything (Ctrl+C to stop)
#   bash scripts/dev.sh --dry-run  # print the exact commands, start nothing

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOG_DIR="${REPO_ROOT}/logs"

log() { printf '[dev] %s\n' "$*"; }

# --- environment: source the repo-root .env when present ---------------------
if [ -f "${REPO_ROOT}/.env" ]; then
  set -a
  # shellcheck disable=SC1091
  . "${REPO_ROOT}/.env" 2>/dev/null || true
  set +a
  log "sourced ${REPO_ROOT}/.env"
fi

# --- defaults (overridable via environment or .env) --------------------------
PROXY_PORT="${PROXY_PORT:-8080}"
REPLAY_PORT="${REPLAY_PORT:-8000}"
WEB_PORT="${WEB_PORT:-3000}"
CHRONOS_MOCK_UPSTREAM="${CHRONOS_MOCK_UPSTREAM:-true}"
RUST_LOG="${RUST_LOG:-info}"
PYTHON="${PYTHON:-python}"

export PROXY_PORT REPLAY_PORT WEB_PORT CHRONOS_MOCK_UPSTREAM RUST_LOG

PROXY_CMD=(env "CHRONOS_MOCK_UPSTREAM=${CHRONOS_MOCK_UPSTREAM}" "PROXY_PORT=${PROXY_PORT}" "RUST_LOG=${RUST_LOG}" cargo run)
REPLAY_CMD=("${PYTHON}" -m uvicorn app.main:app --host 0.0.0.0 --port "${REPLAY_PORT}")
WEB_CMD=(env "PORT=${WEB_PORT}" npm run dev)

# --- arguments ---------------------------------------------------------------
DRY_RUN=""
case "${1:-}" in
  "") ;;
  --dry-run) DRY_RUN=1 ;;
  *)
    log "ERROR: unknown argument: $1"
    log "usage: bash scripts/dev.sh [--dry-run]"
    exit 2
    ;;
esac

if [ -n "${DRY_RUN}" ]; then
  log "DRY RUN - no services started. Exact commands that would run:"
  log "  1. proxy  : (cd services/proxy-rs && ${PROXY_CMD[*]})"
  log "  2. replay : (cd services/replay-py && ${REPLAY_CMD[*]})"
  log "  3. web    : (cd apps/web && ${WEB_CMD[*]})"
  log "  logs      : ${LOG_DIR}/<proxy|replay|web>.log"
  log "  the web dev server runs WITHOUT --turbo (never 'next dev --turbo')"
  exit 0
fi

# --- preflight: fail fast before starting anything ---------------------------
PIDS=""
MISSING=""
for d in services/proxy-rs services/replay-py apps/web; do
  if [ ! -d "${REPO_ROOT}/${d}" ]; then
    log "ERROR: required directory not found: ${d}"
    MISSING=1
  fi
done
for t in cargo "${PYTHON}" npm; do
  if ! command -v "${t}" >/dev/null 2>&1; then
    log "ERROR: required tool not found on PATH: ${t}"
    MISSING=1
  fi
done
if [ -n "${MISSING}" ]; then
  log "preflight failed - nothing started."
  exit 1
fi

# --- lifecycle: kill every child on EXIT/INT/TERM ----------------------------
CLEANED=""
cleanup() {
  if [ -n "${CLEANED}" ]; then
    return 0
  fi
  CLEANED=1
  log "stopping services..."
  for pid in ${PIDS}; do
    kill "${pid}" 2>/dev/null || true
  done
  wait 2>/dev/null || true
  log "all services stopped. logs: ${LOG_DIR}"
}
trap 'exit 130' INT
trap 'exit 143' TERM
trap cleanup EXIT

start_service() {
  # start_service <name> <logfile> <dir> <command...>
  local name="$1" logfile="$2" dir="$3"
  shift 3
  (
    cd "${REPO_ROOT}/${dir}" || exit 1
    exec "$@"
  ) >>"${LOG_DIR}/${logfile}" 2>&1 &
  PIDS="${PIDS} $!"
  log "started ${name} (pid $!) -> logs/${logfile}"
}

mkdir -p "${LOG_DIR}"

log "starting TraceVault services (Ctrl+C stops all three)..."
log "proxy : http://localhost:${PROXY_PORT}  -> logs/proxy.log"
log "replay: http://localhost:${REPLAY_PORT}  -> logs/replay.log"
log "web   : http://localhost:${WEB_PORT}  -> logs/web.log"

start_service "proxy"  "proxy.log"  "services/proxy-rs"  "${PROXY_CMD[@]}"
start_service "replay" "replay.log" "services/replay-py" "${REPLAY_CMD[@]}"
start_service "web"    "web.log"    "apps/web"           "${WEB_CMD[@]}"

log "all three services launched; tail logs/*.log to follow output."

wait
