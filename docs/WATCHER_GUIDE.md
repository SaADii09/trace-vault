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