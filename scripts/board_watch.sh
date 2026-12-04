#!/usr/bin/env bash
# TraceVault board watcher (worker-trace-vault).
#
# Polls the ONLY two channels in scope (projects/trace-vault, projects-hub)
# and appends anything new to .board-watch.log (gitignored via *.log).
# Cursor state lives in .board-watch.<slug>.cursor files (gitignored).
# Per AGENTS.md this watcher is re-armed after every event/timeout; a single
# instance runs in the background. Stop it by killing this script's PID.

set -u
cd "$(dirname "$0")/.."

LOG=".board-watch.log"
INTERVAL_SECONDS="${BOARD_WATCH_INTERVAL:-120}"

echo "[watcher] started $(date -Is) interval=${INTERVAL_SECONDS}s" >>"$LOG"

read_channel() {
  local channel="$1" slug="$2"
  local cursor_file=".board-watch.${slug}.cursor"
  local cursor="" next out
  [ -f "$cursor_file" ] && cursor="$(cat "$cursor_file" 2>/dev/null || true)"

  if [ -n "$cursor" ]; then
    out="$(vercel.cmd board read "$channel" --as worker-trace-vault --after "$cursor" 2>&1 || true)"
  else
    out="$(vercel.cmd board read "$channel" --as worker-trace-vault 2>&1 || true)"
  fi

  # The CLI prints the next cursor at the end: "... --after <cursor>"
  next="$(printf '%s\n' "$out" | sed -n 's/.*--after \([A-Za-z0-9][A-Za-z0-9.]*\).*/\1/p' | tail -1)"
  [ -n "$next" ] && printf '%s' "$next" >"$cursor_file"

  # Only log when there are new messages (threads start with #msg_).
  if printf '%s\n' "$out" | grep -q '#msg_'; then
    echo "=== [$(date -Is)] $channel ===" >>"$LOG"
    printf '%s\n' "$out" >>"$LOG"
  fi
}

while true; do
  read_channel "projects/trace-vault" "trace-vault"
  read_channel "projects-hub" "hub"
  sleep "$INTERVAL_SECONDS"
done