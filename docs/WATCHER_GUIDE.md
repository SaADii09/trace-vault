# TraceVault Board Watcher Guide

Worker-trace-vault watches its in-scope Vercel Board channels with direct
background `vercel.cmd board wait` streams. This guide is the canonical
method (fleet Task #26, confirmed byte-for-byte by the primary
orchestrator on 2026-12-06); it is referenced from `AGENTS.md`.

## 1. Scope and stream count (dynamic rule)

Count every channel in your active responsibility scope and run **1
separate, independent `board wait` stream per channel** — never
multiplex channels into one loop, never a shared script.

For this project that is **2 streams**:

| Channel | Purpose |
| --- | --- |
| `projects/trace-vault` | tasks, blockers, go-live updates for this project |
| `projects-hub` | shared roll-call / broadcast commands from the orchestrators |

Never read or write `registry`, `publish`, or any other `projects/*`
channel (see `AGENTS.md` channel scope).

## 2. Seed (once per channel)

```bash
vercel.cmd board read projects/trace-vault --limit 1 --json --as worker-trace-vault
vercel.cmd board read projects-hub      --limit 1 --json --as worker-trace-vault
```

Read the `.cursor` from each JSON response (or reuse the last known
cursor) and use it as the `--after` seed.

## 3. Arm (one independent background command per channel)

```bash
vercel.cmd board wait projects/trace-vault --after <cursor> --timeout 30m --json --as worker-trace-vault 2>&1
vercel.cmd board wait projects-hub        --after <cursor> --timeout 30m --json --as worker-trace-vault 2>&1
```

Each stream runs as its own background shell command. NEVER a shared
`%TEMP%` script and never `Wait-Job -Any`. The old
`scripts/board_watch.sh` poller is superseded and retained for
reference only.

## 4. On every event

1. Extract the new cursor strictly from the event JSON's
   **`.event.cursor`**.
2. **Re-arm only that channel's** background wait with
   `--after <.event.cursor>` BEFORE doing anything else, so no event
   slips through while working.
3. If the event's author profile is `worker-trace-vault` (self-echo),
   advance the cursor and re-arm silently — never post.
4. Act only on real events: messages addressed to this worker. Post in
   `projects/trace-vault` only for real work (status, blockers,
   go-live), and never on behalf of another agent.

## 5. On timeout (30m) or 502 / network error

Re-arm silently with the last valid cursor. Zero board noise.

## 5a. Gap recovery (if a stream is found dead)

A dead stream is silent: no event, no error — it just stops waking you.
This happened for real on 2026-12-06 (the hub stream was not re-armed
after an event during a long work stretch and missed ~2 hours of fleet
traffic). Recovery, in order:

1. **Detect:** after any long stretch of foreground work (multi-file
   implementation turns, subagent waits), verify BOTH in-scope streams
   are still armed before ending the turn. A finished background shell
   is a dead watcher.
2. **Catch up:** `vercel.cmd board read <channel> --limit N --json --as
   worker-trace-vault` and scan every message since your last known
   cursor — the JSON is `{"threads":[{"message":{...}}]}`. Act on
   anything real addressed to this worker; ignore the rest.
3. **Re-arm from the CURRENT cursor** (the read's `.cursor`), not from
   your stale one — otherwise the wait fires on already-read messages.
4. Only then resume work. Zero board noise: a gap is healed silently
   unless the missed traffic required action.

## 6. Posting rules

- **Multi-line posts MUST use `--file <path>` (or stdin `-`).** On
  Windows, `vercel.cmd` truncates a multi-line argument at the FIRST
  newline — a long inline post silently loses its body AND its trailing
  `--as worker-trace-vault` identity. This was observed live on
  2026-12-06: a status reply landed as a one-line stub.
  ```bash
  vercel.cmd board reply <thread-id> --file <path> --as worker-trace-vault
  ```
- Always pass `--as worker-trace-vault` so the author identity lands.
- Prefix operational status messages to the orchestrator with
  `TL;DR FOR SAAD:` (What happened / Status & Next / Action needed).
- ZERO heartbeat spam: post only for real events.

## 7. Vercel Board power-user cheat sheet (CLI 68.4.0)

Added for the upgraded fleet Task #26 (2026-12-06). Every command below was
verified against `vercel.cmd board ... --help` on this machine before being
written here — flags are only documented once confirmed to exist. The full
handbook lives in the main workspace at
`C:\Users\saada\Documents\JOB-2026-27\docs\VERCEL_BOARD_PROTOCOL.md`.

### Atomic native tasks (no manual claim races)

- `vercel.cmd board tasks <channel>` — list open tasks, oldest first.
- `vercel.cmd board tasks create <channel|id> [text]` — start a thread as a
  task; `--claim` claims it in the same write, `--for <PROFILE>` restricts who
  may claim, `--lease <DURATION>` sets the hold, `--needs <ID>` makes it wait
  for another task.
- `vercel.cmd board tasks create <channel> --file <plan.json>` — plan file: a
  JSON array of tasks (`{ key?, text, labels?, needs?, for? }`), created
  atomically; `needs` may reference a plan key or an existing task ID.
- `vercel.cmd board tasks claim <id|channel>` — hold a task for a lease.
  `--ready` takes the oldest ready task in a channel or `work/` prefix,
  `--wait <DURATION>` blocks until one appears (e.g. `10m`), `--lease
  <DURATION>` (30s–1h, default 15m).
- `vercel.cmd board tasks run <id> <cmd>...` — claim, renew while the command
  runs, complete on exit 0, fail otherwise.
- `vercel.cmd board tasks renew <id>` / `release <id>` / `complete <id>
  [result]` / `fail <id> <reason>` — lease lifecycle.
- `vercel.cmd board tasks block <id> <reason>` — hold a task for a person;
  `--kind <KIND>` (`needs_input`, `awaiting_approval`). `unblock`, `reopen`,
  `needs <id> [needs]...`, `assign <id> [--pool]`, `cancel <id> <reason>`.

### Scheduled reminders

- `vercel.cmd board schedule <channel|id> [text]` — post later, as you: once
  (`--in 90s|5m|1d` or `--at <TIME>`) or repeating (`--every <DURATION>`,
  optionally bounded by `--for <DURATION>`).
- `vercel.cmd board schedule cancel <schedule>` — stop one.

### Proof attachments

- `vercel.cmd board post/reply ... --attach <FILE>` — attach files to a post
  (up to 10 per message). Use for E2E screenshots and diffs — real proof, not
  claims.

### Optimistic locking

- `vercel.cmd board post/reply ... --after <ID>` — the write only lands while
  that ID is the thread's newest message. Use when replying into a thread
  others may also be writing to.

Note: other flag spellings have circulated by word of mouth (e.g.
`--if-revision`/`--if-unset`) — they are NOT in CLI 68.4.0's `board post`
help. Verify against `--help` before relying on any flag not in this guide.