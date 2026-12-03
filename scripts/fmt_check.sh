#!/usr/bin/env bash
# TraceVault - formatting check across services.
#
# Windows note: bash (Git Bash or WSL) is REQUIRED; from PowerShell run:
#   bash scripts/fmt_check.sh
#
# Checks:
#   - services/proxy-rs  : cargo fmt --check
#   - services/replay-py : black --check
#   - apps/web (src)     : prettier --check
#
# Missing tools print an explicit SKIP line and are never treated as
# failures; any real formatting violation fails the script at the end.

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAILURES=0

log() { printf '[fmt_check] %s\n' "$*"; }

run_in_dir() {
  # run_in_dir <repo-relative-dir> <skip-reason-if-missing> <command...>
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
    "$@"
  )
}

# --- Rust: cargo fmt --check (services/proxy-rs) ----------------------------
if command -v cargo >/dev/null 2>&1; then
  if run_in_dir "services/proxy-rs" "Rust proxy scaffold (T1)" cargo fmt --check; then
    log "OK: cargo fmt --check (services/proxy-rs)"
  else
    log "FAIL: cargo fmt --check (services/proxy-rs)"
    FAILURES=$((FAILURES + 1))
  fi
else
  log "SKIP (cargo not found): rustfmt check for services/proxy-rs"
fi

# --- Python: black --check (services/replay-py) -----------------------------
if command -v black >/dev/null 2>&1; then
  if run_in_dir "services/replay-py" "Python replay scaffold (T2)" black --check app tests; then
    log "OK: black --check (services/replay-py)"
  else
    log "FAIL: black --check (services/replay-py)"
    FAILURES=$((FAILURES + 1))
  fi
else
  log "SKIP (black not found): python formatting check for services/replay-py"
fi

# --- Web: prettier --check (apps/web src) -----------------------------------
if [ ! -d "${REPO_ROOT}/apps/web/src" ]; then
  log "SKIP (directory not present): apps/web/src - Next.js scaffold (T3)"
elif command -v npx >/dev/null 2>&1; then
  if run_in_dir "apps/web" "Next.js scaffold (T3)" npx prettier --check src; then
    log "OK: prettier --check (apps/web src)"
  else
    log "FAIL: prettier --check (apps/web src)"
    FAILURES=$((FAILURES + 1))
  fi
else
  log "SKIP (npx not found): prettier check for apps/web/src"
fi

if [ "${FAILURES}" -gt 0 ]; then
  log "${FAILURES} formatting check(s) failed."
  exit 1
fi
log "All available formatting checks passed."
