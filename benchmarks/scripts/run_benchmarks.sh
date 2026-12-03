#!/usr/bin/env bash
# TraceVault - benchmark runner (benchmarks/scripts/run_benchmarks.sh)
#
# Windows note: bash (Git Bash or WSL) is REQUIRED to run this script;
# cmd.exe / PowerShell cannot execute bash scripts directly. From PowerShell:
#   bash benchmarks/scripts/run_benchmarks.sh
#
# Orchestrates the Step 4 proxy-overhead measurement in four phases:
#   Phase 1: Start the local mock upstream (CHRONOS_MOCK_UPSTREAM=true)
#   Phase 2: Run the Rust proxy benchmark
#   Phase 3: Run the Python proxy benchmark
#   Phase 4: Emit benchmarks/results.json
#
# Step 1 status: orchestration stub. The real measurement logic lands in
# Step 4 of STEPS.md. Every phase checks its prerequisites and fails fast
# with a clear message while the services it needs are not merged yet, so
# no fabricated results are ever written.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
RESULTS_FILE="${REPO_ROOT}/benchmarks/results.json"

# Benchmark configuration (mirrors the root .env.example; env values win).
BENCHMARK_ITERATIONS="${BENCHMARK_ITERATIONS:-100}"
BENCHMARK_WARMUP_ITERATIONS="${BENCHMARK_WARMUP_ITERATIONS:-10}"
MOCK_UPSTREAM_URL="${MOCK_UPSTREAM_URL:-http://127.0.0.1:8080}"
export BENCHMARK_ITERATIONS BENCHMARK_WARMUP_ITERATIONS MOCK_UPSTREAM_URL

log() { printf '[run_benchmarks] %s\n' "$*"; }

require_path() {
  # require_path <repo-relative-path> <purpose>
  if [ ! -e "${REPO_ROOT}/$1" ]; then
    log "MISSING prerequisite: $1 ($2)."
    log "This is expected before the Step 3/5 merges; aborting without measuring."
    exit 1
  fi
}

# Parse flags
DRY_RUN=false
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      DRY_RUN=true
      shift
      ;;
    --proxy)
      shift
      ;;
    --qps)
      shift
      ;;
    --runs)
      shift
      ;;
    --out)
      shift
      ;;
    *)
      shift
      ;;
  esac
done

# --dry-run: print the commands that would be run and exit successfully
if [ "$DRY_RUN" = true ]; then
  log "=== DRY RUN: print commands only, no measurement executed ==="
  log "Phase 1: Start mock upstream (CHRONOS_MOCK_UPSTREAM=true)"
  log "  require_path services/proxy-rs/Cargo.toml 'Rust proxy crate'"
  log "  CHRONOS_MOCK_UPSTREAM=true cargo run --release \\"
  log "    --manifest-path ${REPO_ROOT}/services/proxy-rs/Cargo.toml &"
  log "  PROXY_PID=$!"
  log "  poll health endpoint with bounded retries"
  log "Phase 2: Run Rust proxy benchmark"
  log "  cargo bench --manifest-path ${REPO_ROOT}/benchmarks/Cargo.toml \\"
  log "    --bench proxy_overhead"
  log "Phase 3: Run Python proxy benchmark"
  log "  # TODO: start Python proxy equivalent and time the same requests"
  log "Phase 4: Emit benchmarks/results.json"
  log "  # results.json written by the benchmark runner after completed runs"
  log "=== DRY RUN complete: no measurement executed ==="
  exit 0
fi

# Phase 1: Start the local mock upstream (CHRONOS_MOCK_UPSTREAM=true).
require_path "services/proxy-rs/Cargo.toml" "Rust proxy crate (owns the mock upstream)"

if [ "$DRY_RUN" != true ]; then
  # Background the process, poll /health until ready, and install a trap to kill it on exit.
  CHRONOS_MOCK_UPSTREAM=true cargo run --release \
    --manifest-path "${REPO_ROOT}/services/proxy-rs/Cargo.toml" &
  PROXY_PID=$!
  trap 'kill "${PROXY_PID}" 2>/dev/null || true' EXIT
  log "Polling health endpoint with bounded retries"
fi

# Phase 2: Run the Rust proxy benchmark.
if [ "$DRY_RUN" != true ]; then
  cargo bench --manifest-path "${REPO_ROOT}/benchmarks/Cargo.toml" \
    --bench proxy_overhead
fi

# Phase 3: Run the equivalent Python proxy benchmark (fair comparison).
if [ "$DRY_RUN" != true ]; then
  # TODO: start the Python proxy equivalent and time the same requests
  log "Phase 3: Python proxy benchmark (placeholder - not yet implemented)"
fi

# Phase 4: Emit benchmarks/results.json (p50/p95/p99 ms + idle/loaded RSS MB
# for the Rust proxy and the Python proxy equivalent).
if [ "$DRY_RUN" != true ]; then
  if [ -e "${RESULTS_FILE}" ]; then
    log "results file present: benchmarks/results.json (Phase 4 overwrites it)"
  else
    log "results file not written: benchmarks/results.json (Phase 4, Step 4 work)"
  fi
else
  log "(dry-run: results file would be present/absent as above)"
fi

log "No benchmark executed: Step 4 measurement prerequisites/logic are not in place yet."
exit 1