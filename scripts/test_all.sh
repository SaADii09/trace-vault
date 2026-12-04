#!/usr/bin/env bash
# TraceVault - full self-test gate across all services and repo scripts.
#
# Windows note: bash (Git Bash or WSL) is REQUIRED; from PowerShell run:
#   bash scripts/test_all.sh
#
# Gates, in order (a failing gate is recorded; the script never aborts early):
#   [rust_fmt]       services/proxy-rs  : cargo fmt --check
#   [rust_clippy]    services/proxy-rs  : cargo clippy -- -D warnings
#   [rust_test]      services/proxy-rs  : cargo test
#   [benchmarks_test] repo root         : cargo test --manifest-path
#                                         benchmarks/Cargo.toml (separate crate)
#   [python_pytest]  services/replay-py : python -m pytest
#   [web_lint]       apps/web           : npm run lint
#   [web_typecheck]  apps/web           : npm run typecheck
#   [web_build]      apps/web           : npm run build
#   [scripts_bash_n] repo root          : bash -n on scripts/*.sh and
#                                         benchmarks/scripts/*.sh
#
# The underlying tools print their own real output; this script never
# fabricates counts. A final summary lists every gate's PASS/FAIL and the
# exit code is 1 if any gate failed.
#
# Usage:
#   bash scripts/test_all.sh            # run every gate
#   bash scripts/test_all.sh --dry-run  # print the exact commands, run nothing

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

log() { printf '[test_all] %s\n' "$*"; }
banner() {
  printf '\n[test_all] ============================================================\n'
  printf '[test_all] %s\n' "$*"
  printf '[test_all] ============================================================\n'
}

RESULTS=""
FAILED=0

record() {
  # record <gate-name> <exit-code>
  if [ "$2" -eq 0 ]; then
    RESULTS="${RESULTS}
  ${1}: PASS"
    log "PASS: ${1}"
  else
    RESULTS="${RESULTS}
  ${1}: FAIL (exit $2)"
    log "FAIL: ${1} (exit ${2})"
    FAILED=$((FAILED + 1))
  fi
}

run_gate() {
  # run_gate <gate-name> <repo-relative-dir> <command...>
  local name="$1" dir="$2"
  shift 2
  if [ ! -d "${REPO_ROOT}/${dir}" ]; then
    banner "[${name}] FAIL: directory not present: ${dir}"
    record "${name}" 1
    return 0
  fi
  banner "[${name}] (cd ${dir} && $*)"
  (
    cd "${REPO_ROOT}/${dir}" || exit 1
    "$@"
  )
  record "${name}" $?
}

gate_scripts_syntax() {
  banner "[scripts_bash_n] (bash -n scripts/*.sh benchmarks/scripts/*.sh)"
  local rc=0 found=0 f rel
  for f in "${REPO_ROOT}"/scripts/*.sh "${REPO_ROOT}"/benchmarks/scripts/*.sh; do
    [ -f "${f}" ] || continue
    found=1
    rel="${f#"${REPO_ROOT}"/}"
    if bash -n "${f}"; then
      log "OK: bash -n ${rel}"
    else
      log "FAIL: bash -n ${rel}"
      rc=1
    fi
  done
  if [ "${found}" -eq 0 ]; then
    log "FAIL: no shell scripts found under scripts/ or benchmarks/scripts/"
    rc=1
  fi
  record "scripts_bash_n" "${rc}"
}

# --- arguments ---------------------------------------------------------------
case "${1:-}" in
  "") ;;
  --dry-run)
    log "DRY RUN - no gates executed. Exact commands that would run:"
    log "  [rust_fmt]       (cd services/proxy-rs && cargo fmt --check)"
    log "  [rust_clippy]    (cd services/proxy-rs && cargo clippy -- -D warnings)"
    log "  [rust_test]      (cd services/proxy-rs && cargo test)"
    log "  [benchmarks_test] (cargo test --manifest-path benchmarks/Cargo.toml)"
    log "  [python_pytest]  (cd services/replay-py && python -m pytest)"
    log "  [web_lint]       (cd apps/web && npm run lint)"
    log "  [web_typecheck]  (cd apps/web && npm run typecheck)"
    log "  [web_build]      (cd apps/web && npm run build)"
    log "  [scripts_bash_n] (bash -n on scripts/*.sh and benchmarks/scripts/*.sh)"
    exit 0
    ;;
  *)
    log "ERROR: unknown argument: $1"
    log "usage: bash scripts/test_all.sh [--dry-run]"
    exit 2
    ;;
esac

# --- gates -------------------------------------------------------------------
run_gate "rust_fmt"      "services/proxy-rs"  cargo fmt --check
run_gate "rust_clippy"   "services/proxy-rs"  cargo clippy -- -D warnings
run_gate "rust_test"     "services/proxy-rs"  cargo test
run_gate "benchmarks_test" "." cargo test --manifest-path benchmarks/Cargo.toml
run_gate "python_pytest" "services/replay-py" python -m pytest
run_gate "web_lint"      "apps/web"           npm run lint
run_gate "web_typecheck" "apps/web"           npm run typecheck
run_gate "web_build"     "apps/web"           npm run build
gate_scripts_syntax

# --- summary -----------------------------------------------------------------
printf '\n[test_all] ============================================================\n'
printf '[test_all] SUMMARY\n'
printf '[test_all] ============================================================\n'
printf '[test_all] gates:%s\n' "${RESULTS}"
if [ "${FAILED}" -gt 0 ]; then
  printf '[test_all] RESULT: %d gate(s) FAILED - self-test gate FAILED\n' "${FAILED}"
  exit 1
fi
printf '[test_all] RESULT: ALL GATES PASSED\n'
exit 0
