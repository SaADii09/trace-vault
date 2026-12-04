# TraceVault Step 5 Implementation Plan — Python FastAPI Trajectory Replay & Evals

## Executive Summary

**Goal:** Implement the deterministic trajectory replay and regression diffing service (`services/replay-py`) with three endpoints (`GET /health`, `POST /replay/run`, `POST /replay/diff`), a golden trajectory fixture directory, and `>=12` pytest tests. The service compares golden tool-call traces against candidate prompt/policy versions for regression detection.

**Work mode:** Single main folder on `main` branch — NO worktree (sequential feature work; AGENTS.md hard rule). One writer (the `coder` subagent).

**Current state:** Scaffold exists with honest `501 NotImplementedError` stubs in `replay_engine.py` and `diff_engine.py`. `/health` works (2 tests pass). Models, routers, config, and test fixtures are scaffolded per Step 1.

---

## 1. Trajectory Domain Model

A **golden trajectory** is a recorded agent run serving as the "expected" baseline:
`id` (uuid), `task` (str), `model` (str), `prompt_version` (semver str), `policy_version` (semver str), `steps` (list[Step]), `metadata` (dict: tenant, seed, total_cost_microcents, budget_remaining_microcents, captured_at, policy_version...).

**Step** (exists in `trajectory.py`): `index` (int >= 0), `role` ("system"|"user"|"assistant"|"tool"), `content` (str|null), `tool_calls` (list[ToolCall]).
**ToolCall**: `id`, `name`, `arguments` (dict), `result` (Any), `duration_ms` (float|null), `error` (str|null).

### POST /replay/run request
```json
{"trajectory_id": "uuid", "candidate_prompt_version": "v1.3.0", "candidate_policy_version": "v2.1.0", "seed": 42, "override_model": "gpt-4o-mini"}
```
`trajectory_id`, `candidate_prompt_version`, `candidate_policy_version` required; `seed` (default golden's seed or 42), `override_model` (default golden's model) optional.
**Response:** the replayed `Trajectory` (same schema as golden) with prompt/policy versions updated to the candidate versions and a new `trace_id` in metadata. Errors: 404 unknown trajectory_id, 422 malformed.

### POST /replay/diff request
```json
{"golden": { /* full Trajectory */ }, "candidate": { /* full Trajectory */ }}
```
**Response (DiffResult):**
```json
{
  "trajectory_id": "uuid", "is_match": true, "similarity": 0.98,
  "first_divergence_index": null, "divergence_kind": null,
  "summary": {"total_steps": 10, "matching_steps": 9, "missing_steps": 0, "extra_steps": 0,
              "field_drifts": 1, "policy_block_differences": 0, "budget_differences": 0},
  "differences": [{"step_index": 5, "kind": "field_drift", "field": "tool_calls[0].arguments.temperature",
                   "golden_value": 0.7, "candidate_value": 0.3, "severity": "minor"}]
}
```
Divergence kinds: `missing_step`, `extra_step`, `field_drift`, `policy_block_difference`, `budget_difference`, `tool_error_difference`.

---

## 2. DeterministicReplayEngine Design

**No runtime dependency on proxy-rs** (architectural separation; language boundary; determinism requires a FROZEN policy snapshot, not live code; goldens are captured against a specific policy/prompt version). The engine ports the minimal deterministic subset of policy logic (denylist matching, budget math, redaction) as pure Python functions, versioned alongside goldens.

- Prompt version selects which canned mock response set (`golden/mock_responses/vX.Y.Z_responses.json`).
- Policy version selects which compiled ruleset (`golden/policies/vX.Y.Z.json`: rule IDs, patterns, pricing table).
- Determinism mechanics: fixed seeds (seed + step_index), `created = 0`, no `datetime.now()`, no network, steps processed in `index` order, tool calls sorted by `id`, integer micro-cents only, canonical JSON (`sort_keys=True`, tight separators) for all comparisons.

---

## 3. TrajectoryDiffEngine Design

1. Step count match: length delta → `missing_step`/`extra_step` per index; `first_divergence_index` = first diverging index.
2. Per-step (by `index`): `role` exact; `content` normalized (NBSP→space, CRLF→LF, collapse `\s+`, strip); `tool_calls` matched by `id` then name+arguments.
3. Tool arguments/results: normalized JSON compare (`json.dumps(sort_keys=True)`), int-vs-float normalization.
4. Policy-block results: compare `error.code` + `error.data.reasons` structure. Budget/cost: exact int compare of `metadata.total_cost_microcents` / `budget_remaining_microcents`.
5. Severity: `missing_step`/`extra_step` major; `field_drift` minor/major by field; `policy_block_difference` critical; `budget_difference` major; `tool_error_difference` minor.
6. `first_divergence_index`/`divergence_kind`: first step with any difference, highest-severity difference in that step.
7. `similarity = matching_steps / max(len(golden.steps), len(candidate.steps))`; `is_match = similarity >= 1.0 - diff_threshold` (Settings default 0.01).

---

## 4. Golden Trajectories Storage

```
services/replay-py/golden/
├── trajectories/{clean_run,policy_blocked_tool,budget_exceeded,multi_step_tool_chain}.json
├── policies/v1.0.0.json
└── mock_responses/v1.0.0_responses.json
```
Fixtures: `clean_run.json` (happy path, 5 steps, 2 tool calls, within budget); `policy_blocked_tool.json` (step 3 assistant calls execute_command with rm -rf /, -32603, ends early); `budget_exceeded.json` (pre-flight passes, post-flight overage logged in metadata, response still returns); `multi_step_tool_chain.json` (search → fetch → extract → summarize, 9 steps, argument propagation).
Each golden is a single JSON file matching `app/models/trajectory.py` exactly.
Capture (manual, Step 5 scope): run the proxy with CHRONOS_MOCK_UPSTREAM=true, exercise the scenario, transform the trace from GET /v1/traces to Trajectory schema, save. Automation (`scripts/capture_golden.py`) is future work.

---

## 5. Test List (18 tests, exceeds >=12)

Health (existing 2, keep): `test_health_returns_ok`, `test_health_returns_ok_async`.
Replay engine unit (4): `test_replay_engine_run_returns_trajectory`, `test_replay_engine_deterministic_same_seed` (byte-identical canonical JSON), `test_replay_engine_different_seed_changes_output`, `test_replay_engine_unknown_trajectory_id_raises`.
Replay HTTP (3): `test_replay_run_happy_path` (200 + updated versions), `test_replay_run_unknown_golden_404`, `test_replay_run_malformed_payload_422`.
Diff engine unit (4): `test_diff_engine_identical_trajectories` (is_match, similarity 1.0, empty differences), `test_diff_engine_field_drift_detected`, `test_diff_engine_policy_block_difference`, `test_diff_engine_missing_step`.
Diff HTTP (3): `test_replay_diff_happy_path`, `test_replay_diff_empty_golden_set` (extra_step, graceful), `test_replay_diff_malformed_payload_422`.
Integration (2): `test_golden_fixtures_load_and_parse` (all 4 fixtures parse as Trajectory), `test_replay_against_golden_clean_run` (round-trip is_match=true).

---

## 6. Verification Commands

Inside `services/replay-py`: `python -m py_compile app/**/*.py tests/**/*.py`, `ruff check app tests`, `black --check app tests`, `python -m pytest -v` (expect 18 passed). The repo `scripts/test_all.sh` python_pytest gate already runs this suite (no change needed); optionally add a golden-dir check (>=4 JSON files).

---

## 7. Risks & Edge Cases

Float/int cost determinism (int micro-cents only; ceiling division `(tokens * rate + 999) // 1000`); JSON key ordering (canonical dumps); unicode/NBSP/CRLF content normalization; lazy golden loading (dict by id, not startup); replay performance (<10ms target, in-process); policy-semantics change invalidating goldens (explicit policy_version per golden + startup warning for unknown versions; archive old sets); seed leakage (seed per run, seed+step_index per step, no global random pollution); null tool results (skip result compare when unrecorded); unknown candidate metadata keys (ignore, compare only known cost/budget fields).

---

## 8. Commit Split (small, independently verified; gate after each)

C1 `golden/trajectories/` 4 fixtures — `feat(replay): add golden trajectory fixtures (clean, policy-block, budget, multi-step)` — pytest tests/test_golden_fixtures.py
C2 `golden/policies/v1.0.0.json` + `golden/mock_responses/v1.0.0_responses.json` — `feat(replay): add policy v1.0.0 ruleset + mock response set` — py_compile replay_engine.py
C3 `app/services/replay_engine.py` — `feat(replay): implement DeterministicReplayEngine with mock upstream + policy version selection` — pytest tests/test_replay_engine.py (4)
C4 `app/routers/replay_run.py` — `feat(replay): wire /replay/run endpoint with validation + error responses` — pytest happy path
C5 `tests/test_replay_run.py` — `test(replay): add /replay/run HTTP and unit tests` — pytest file
C6 `app/services/diff_engine.py` — `feat(replay): implement TrajectoryDiffEngine with step-by-step normalized compare` — pytest tests/test_diff_engine.py (4)
C7 `app/routers/replay_diff.py` — `feat(replay): wire /replay/diff endpoint with validation` — pytest happy path
C8 `tests/test_replay_diff.py` — `test(replay): add /replay/diff HTTP, unit, and integration tests` — pytest file
C9 `tests/test_golden_fixtures.py` — `test(replay): add golden fixture load test + clean_run round-trip` — pytest file
C10 `app/config.py` + `app/main.py` — `chore(replay): wire Settings.golden_trajectories_dir into engine constructors` — full pytest suite
C11 PROGRESS — ORCHESTRATOR ONLY.

Chunk-friendly: C1-C5 (replay run path) and C6-C10 (diff path + wiring) are independently verifiable.

---

## 9. Branch vs Single-Folder

**Single folder, main — NO worktree.** Single writer; sequential dependency chain; hard-rule compliance.

---

## 10. File Change Summary

`services/replay-py/golden/trajectories/*.json` (4 new fixtures), `golden/policies/v1.0.0.json`, `golden/mock_responses/v1.0.0_responses.json`; `app/services/replay_engine.py` (stub → full engine), `app/services/diff_engine.py` (stub → full engine); `app/routers/replay_run.py` + `replay_diff.py` (wire engines, 404/422); `app/config.py` + `app/main.py` (engine wiring); tests: test_replay_engine.py, test_replay_run.py, test_diff_engine.py, test_replay_diff.py, test_golden_fixtures.py.

---

**Plan complete.** Persisted by the orchestrator (the planner is read-only and could not write it); `coder` executes C1-C10 in the single main folder on `main`, verification gate after each commit; C11 is the orchestrator's.