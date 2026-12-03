#!/usr/bin/env bash
# TraceVault - benchmark runner (benchmarks/scripts/run_benchmarks.sh)
#
# Windows note: bash (Git Bash or WSL) is REQUIRED to run this script;
# cmd.exe / PowerShell cannot execute bash scripts directly. From PowerShell:
#   bash benchmarks/scripts/run_benchmarks.sh
#
# Orchestrates the Step 4 proxy-overhead measurement in four phases:
#   Phase 1: Start the local mock upstream (CHRONOS_MOCK_UPSTREAM=true)
#   Phase 2: Run the Criterion benches (Rust proxy overhead)
#   Phase 3: Run the equivalent Python proxy benchmark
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

# ---------------------------------------------------------------------------
# Phase 1: Start the local mock upstream (CHRONOS_MOCK_UPSTREAM=true).
# The Rust proxy ships the deterministic mock upstream; launching it with
# CHRONOS_MOCK_UPSTREAM=true keeps every benchmark request local and free.
# Step 4 will background the process, poll /health until ready, and install
# a trap to kill it on exit.
# ---------------------------------------------------------------------------
require_path "services/proxy-rs/Cargo.toml" "Rust proxy crate (owns the mock upstream)"
# TODO(Step 4):
#   CHRONOS_MOCK_UPSTREAM=true cargo run --release \
#     --manifest-path "${REPO_ROOT}/services/proxy-rs/Cargo.toml" &
#   PROXY_PID=$!
#   trap 'kill "${PROXY_PID}" 2>/dev/null || true' EXIT
#   poll "${MOCK_UPSTREAM_URL}/health" until ready (bounded retries)

# ---------------------------------------------------------------------------
# Phase 2: Run the Criterion benches (Rust proxy overhead).
# ---------------------------------------------------------------------------
# TODO(Step 4):
#   cargo bench --manifest-path "${REPO_ROOT}/benchmarks/Cargo.toml" \
#     --bench proxy_overhead

# ---------------------------------------------------------------------------
# Phase 3: Run the equivalent Python proxy benchmark (fair comparison).
# The Python FastAPI proxy equivalent (and its final location) is created in
# Step 4; it must drive the same mock upstream with the same request mix.
# ---------------------------------------------------------------------------
# TODO(Step 4): start the Python proxy equivalent and time the same requests.

# ---------------------------------------------------------------------------
# Phase 4: Emit benchmarks/results.json (p50/p95/p99 ms + idle/loaded RSS MB
# for the Rust proxy and the Python proxy equivalent).
# ---------------------------------------------------------------------------
if [ -e "${RESULTS_FILE}" ]; then
  log "results file present: benchmarks/results.json (Phase 4 overwrites it)"
else
  log "results file not written: benchmarks/results.json (Phase 4, Step 4 work)"
fi

log "No benchmark executed: Step 4 measurement prerequisites/logic are not in place yet."
exit 1
