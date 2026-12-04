#!/usr/bin/env bash
# TraceVault - local CI gate reproduction script.
# Mirrors the .github/workflows/ci.yml jobs locally so a developer can
# reproduce the CI checks without pushing to GitHub.
#
# Usage:
#   bash scripts/ci_verify.sh
#
# Prints which gate it runs (banners), then executes the same commands
# the GitHub Actions workflow runs.  Exits non-zero if any gate fails.

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

log() { printf '[ci_verify] %s\n' "$*"; }
banner() {
  printf '\n[ci_verify] ==============================================================\n'
  printf '[ci_verify] %s\n' "$1"
  printf '[ci_verify] ==============================================================\n'
}

FAILED=0
RESULTS=""

record() {
  local name="$1" rc="$2"
  if [ "$rc" -eq 0 ]; then
    RESULTS="${RESULTS}${name}: PASS"$'\n'
    log "PASS: ${name}"
  else
    RESULTS="${RESULTS}${name}: FAIL (exit ${rc})"$'\n'
    log "FAIL: ${name} (exit ${rc})"
    FAILED=$((FAILED + 1))
  fi
}

run_gate() {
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

# ---- Rust job ----
banner "RUST JOB"
# cargo fmt --check (services/proxy-rs)
run_gate "rust_fmt" "services/proxy-rs" cargo fmt --check
# cargo clippy -- -D warnings (services/proxy-rs)
run_gate "rust_clippy" "services/proxy-rs" cargo clippy -- -D warnings
# cargo test (services/proxy-rs)
run_gate "rust_test" "services/proxy-rs" cargo test
# cargo test --manifest-path benchmarks/Cargo.toml (repo root)
run_gate "benchmarks_test" "." cargo test --manifest-path benchmarks/Cargo.toml

# ---- Python job ----
banner "PYTHON JOB"
# python -m pytest (services/replay-py)
run_gate "python_pytest" "services/replay-py" python -m pytest
# ruff check (services/replay-py app and tests)
run_gate "ruff_check" "services/replay-py" ruff check app tests
# black --check (services/replay-py app and tests)
run_gate "black_check" "services/replay-py" black --check app tests

# ---- Web job ----
banner "WEB JOB"
# npm ci (apps/web)
run_gate "web_npm_ci" "apps/web" npm ci
# npm run lint
run_gate "web_lint" "apps/web" npm run lint
# npm run typecheck
run_gate "web_typecheck" "apps/web" npm run typecheck
# npm run build
run_gate "web_build" "apps/web" npm run build

# ---- Scripts syntax check ----
banner "SCRIPTS JOB"
# bash -n on scripts/*.sh and benchmarks/scripts/*.sh (each file checked
# individually so a single failure is reported and recorded).
scripts_rc=0
for f in "${REPO_ROOT}"/scripts/*.sh "${REPO_ROOT}"/benchmarks/scripts/*.sh; do
  [ -f "${f}" ] || continue
  if bash -n "${f}"; then
    log "OK: bash -n ${f#"${REPO_ROOT}"/}"
  else
    log "FAIL: bash -n ${f#"${REPO_ROOT}"/}"
    scripts_rc=1
  fi
done
record "scripts_bash_n" "${scripts_rc}"

# ---- Summary ----
printf '\n[ci_verify] ==============================================================\n'
printf '[ci_verify] SUMMARY\n'
printf '[ci_verify] ==========================================================\n'
printf '[ci_verify] gates:%s\n' "${RESULTS}"
if [ "${FAILED}" -gt 0 ]; then
  printf '[ci_verify] RESULT: %d gate(s) FAILED - CI verify FAILED\n' "${FAILED}"
  exit 1
fi
printf '[ci_verify] RESULT: ALL GATES PASSED\n'
exit 0