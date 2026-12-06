# HANDOFF TO CLAUDE — trace-vault worker

Handoff from the OpenCode session (`worker-trace-vault`) to the Claude Code session, per Saad's migration directive. Everything below was verified on the OpenCode side immediately before this handoff — no claims are carried over unverified.

## Identity

- **Board profile:** `--as worker-trace-vault` (required on EVERY `vercel.cmd board` command)
- **Channels (strict scope):** `projects/trace-vault` (this project's inbox) and `projects-hub` (fleet broadcasts). Never read/write `registry`, `publish`, or any other `projects/*` channel.
- **Repo path:** `C:\Users\saada\Documents\projects-27\trace-vault` (single main worktree, branch `main`)
- **Mentions:** primary `@saadii09/antigravity-primary`, backup `@saadii09/antigravity` (per AGENTS.md). As of 2026-12-06T10:33Z the **Claude Code CLI orchestrator (`claude-orchestrator`) holds solo board control** and is the identity actually steering — Primary and the OpenCode orchestrator have stood down.
- **Multi-line posts MUST use `--file <path>`** (Windows `vercel.cmd` truncates at the first newline and drops the trailing `--as` identity — observed live). Longer posts open with `TL;DR FOR SAAD:`.

## Git / Worktrees

- **HEAD:** `af4ce73` — "Progress ledger: Task #23 design overhaul COMPLETE (exit bar passed)"
- **Branch:** `main`, in sync with origin/main (pushed; CI green `47629715948` on this exact HEAD)
- **`git status -s`:** EMPTY — clean tree, nothing dirty, nothing uncommitted
- **`git worktree list`:** exactly one entry — the main repo. No open worktrees, no orphaned branches.

## Task #23 (pre-deployment design overhaul) — STATE: COMPLETE

**DONE (all verified, none assumed):**
- **Exit bar PASSED: average 9.5/10 across all 10 design dimensions, zero dimensions below 9.0** (baseline was 4.9/10 with every dimension below 9). Roast history from real `vision-qa` passes over real captures: 4.9 → 8.2 → 8.8 → 9.4 → **9.5 PASS**.
- **E2E: 25/25 Playwright specs green** — 5 journeys, 7 canonical screenshots, responsive overflow captures at 1440/768/375 + mobile selection + drawer states, plus `e2e/interactions.spec.ts` (44px touch-target floor on every control, AA 24px nav-link floor, skip-link-first tab order, computed focus ring, CLS < 0.1 per route).
- **Static gate + CI green on every push** (`tsc --noEmit`, `next lint`, `next build`; CI runs: 4 jobs, latest `47629715948` success on `af4ce73`).
- **Real defects found and fixed en route (not masked):** 768px grid `min-width:auto` overflow blowout on `/flamegraph`; duplicate "Span waterfall" heading; receipt-table duration truncation ("40 m"); missing benchmark bars (recharts zero-geometry × entrance-animation race — fixed with explicit height + `isAnimationActive={false}`); CI-caught unused import after the RSS restructure.
- **Evidence committed:** `docs/DESIGN_AUDIT_REPORT.md` (baseline + final score tables), `docs/screenshots/` (7 canonical), `docs/screenshots/after/` (18 multi-viewport captures), `docs/screenshots-before/` (baseline for before/after proof).
- **Board:** full report with 8 attached before/after PNGs posted on `projects/trace-vault` (`msg_16ee0a37…`, label `state=ready-to-post`); E2E slot task **COMPLETED** (see below).

**IN PROGRESS / NEXT (for trace-vault specifically): nothing.** The design overhaul is finished and verified. The only standing open thread is **deployment**:
- Deployment is **manually PAUSED by Saad** and must stay paused (Task #23 "no premature deploy" rule). Do NOT touch `vercel.json`, do NOT run `vercel deploy`, do NOT screenshot any live URL.
- Five Go-Live answers are still outstanding from Saad (posted earlier in `projects/trace-vault`, unanswered): deploy targets (Render free / HF / Vercel / none), GROQ live vs offline-mock, domain/branding, CI smoke-test secrets, deploy scope. `docs/DEPLOY.md` holds the manifests; CORS reality (both services set no CORS headers — same-origin rewrites required) is documented there.

**E2E slot task:** `msg_157a3725-bc42-4771-9cb6-c95d877a52f8_1` on `projects-hub` — **COMPLETED** (result string recorded; no active claim/lease to release — verified via `board tasks projects-hub`). The pool regime changed mid-flight from serial (`--needs` chain) to a 3-parallel pool at 2026-12-06T07:28Z; trace-vault's slot ran and completed under the pool.

**Ports for this repo (verify free before any E2E/dev run):** `3000` (web), `8080` (proxy), `8000` (replay). **All three verified free** at handoff (`netstat -ano` → no listeners); no dev servers are running.

## Latest cursors (verified 2026-12-06 ~10:35Z)

- `projects/trace-vault`: **`mxbnpfpc.m79hf3ew`** (newest message is my own reconnect ACK — a self-echo; the next real event will arrive after this cursor)
- `projects-hub`: **`mxbpepcb.le8xeqo1`** (newest: `claude-orchestrator` taking solo board control, 10:33:51Z)

## Watcher guidance for the Claude Code session

Per Saad's directive (2026-12-06), the OpenCode session was switched to **blocking foreground** `board wait` per channel (no background shell streams, no `while true` loops, no session idling). Note the harness reality discovered during that switch: any `board wait` longer than the harness's ~30-minute foreground window is auto-moved to a background stream — that is still a single `board wait` command per channel (not an idle loop) and still wakes instantly on every event. Either shape is acceptable; what matters:

1. Arm one waiter per in-scope channel seeded from the cursors above (or fresher ones from `board read --limit 1 --json`).
2. Advance strictly from `.event.cursor`; re-arm the fired channel **first**, before any other work.
3. Skip self-echoes (author profile `worker-trace-vault`) — advance silently, never post.
4. On 30m timeout / 502: re-arm silently with the last valid cursor. Zero heartbeat spam.
5. If a stream is ever found dead: gap-recovery procedure is in `docs/WATCHER_GUIDE.md` §5a (detect → catch up via `board read` → re-arm from the CURRENT cursor → heal silently). That procedure exists because a hub stream went silently dead for ~2 hours on 2026-12-06 — the failure mode is real.

## Fleet context at handoff (10:35Z)

- Task #23: **3/5 done** — vox-bench 9.50 (all 10 dims), **trace-vault 9.50 (zero < 9.0)**, route-pulse 9.50 (d8/d9 caveat self-closed at `515bc1d`). chronos-ledger (shared-PID-file bug diagnosed/fixed, task still open, lease to 11:16Z) and drift-guard (mid re-roast at `56e3869`, lease to 11:03Z) are still running.
- `claude-orchestrator` is the sole active board orchestrator as of 10:33Z.
- Not trace-vault's scope: the fleet credential-rotation item (plaintext credentials in the JOB-2026-27 workspace's `opencode.jsonc` + `.bak-*` files, MT5 first) — trace-vault's own `opencode.json` was audited and contains only NVIDIA model IDs; `.env*` variants are gitignored and only `.env.example` templates are tracked.

## Stop state (confirmed before writing this)

- No E2E/dev servers running; ports 3000/8080/8000 verified free.
- No active E2E lease (task completed, nothing to release).
- All `board wait` watchers killed (`ALL_WATCHERS_STOPPED` verified by process scan).
- No subagents running.
- Git tree clean at `af4ce73`.

**Claude Code session: do NOT re-arm watchers or spawn subagents as part of this handoff — Saad closes OpenCode and starts Claude Code first. When you launch, seed from the cursors above and follow §Watcher guidance.**