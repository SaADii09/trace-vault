#!/usr/bin/env bash
# TraceVault - clippy lint gate for every Rust crate.
#
# Windows note: bash (Git Bash or WSL) is REQUIRED; from PowerShell run:
#   bash scripts/clippy_check.sh
#
# Checks:
#   - services/proxy-rs : cargo clippy -- -D warnings
#   - benchmarks        : cargo clippy --all-targets -- -D warnings
#     (--all-targets is required for the bench-only crate: plain
#      `cargo clippy` lints no targets when there is no lib/bin.)
#
# Missing tools print an explicit SKIP line and are never treated as
# failures; any lint violation fails the script at the end.

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAILURES=0

log() { printf '[clippy_check] %s\n' "$*"; }

run_clippy() {
  # run_clippy <repo-relative-dir> <skip-reason-if-missing> [extra cargo args...]
  local dir="$1"
  shift
  local missing_reason="$1"
  shift
  if [ ! -d "${REPO_ROOT}/${dir}" ]; then
    log "SKIP (directory not present): ${dir} - ${missing_reason}"
    return 0
  fi
  (
    cd "${REPO_ROOT}/${dir}" || exit 1
    cargo clippy "$@" -- -D warnings
  )
}

if command -v cargo >/dev/null 2>&1; then
  if run_clippy "services/proxy-rs" "Rust proxy scaffold (T1)"; then
    log "OK: cargo clippy -- -D warnings (services/proxy-rs)"
  else
    log "FAIL: cargo clippy -- -D warnings (services/proxy-rs)"
    FAILURES=$((FAILURES + 1))
  fi

  if run_clippy "benchmarks" "benchmark crate scaffold (T4)" --all-targets; then
    log "OK: cargo clippy --all-targets -- -D warnings (benchmarks)"
  else
    log "FAIL: cargo clippy --all-targets -- -D warnings (benchmarks)"
    FAILURES=$((FAILURES + 1))
  fi
else
  log "SKIP (cargo not found): clippy checks for services/proxy-rs and benchmarks"
fi

if [ "${FAILURES}" -gt 0 ]; then
  log "${FAILURES} clippy check(s) failed."
  exit 1
fi
log "All available clippy checks passed."
