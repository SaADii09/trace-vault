# TraceVault Proxy (Python) — `services/proxy-py/`

A FastAPI policy proxy that is an **exact behavioural port** of the Rust axum
proxy in [`services/proxy-rs`](../proxy-rs). It exists for one reason: the
Step 4 proxy-overhead benchmark (`docs/superpowers/plans/2026-12-04-step4-trace-vault.md`)
must compare the Rust proxy against a *functionally identical* Python proxy
so the measured latency difference is the language/runtime, not a behavioural
difference.

## Run

```bash
python -m pip install -e ".[dev]"
uvicorn app.main:app --host 0.0.0.0 --port 8080
```

Environment variables (mirroring `services/proxy-rs/src/main.rs`):

| Variable | Default | Meaning |
| --- | --- | --- |
| `PROXY_PORT` | `8080` | TCP port bound on `0.0.0.0` |
| `PROXY_HOST` | `0.0.0.0` | bind address |
| `CHRONOS_MOCK_UPSTREAM` | `true` | deterministic mock upstream on/off |
| `PROXY_DEFAULT_TOKEN_BUDGET_MICROCENTS` | `1000000` | default per-tenant ceiling |

## Routes

| Route | Method | Rust counterpart |
| --- | --- | --- |
| `/health` | GET | `lib.rs::health` |
| `/v1/chat/completions` | POST | `lib.rs::chat_completions` |
| `/v1/mcp/intercept` | POST | `lib.rs::mcp_intercept` + `mcp.rs::intercept` |
| `/v1/traces` | GET | `lib.rs::list_traces` |
| `/v1/policies` | GET | `lib.rs::list_policies` + `policy.rs::describe` |

## Parity contract

The port is verified line-by-line against the Rust sources by the test suite
(`tests/`). Where the two languages disagree on a detail, the Rust behaviour
wins and the difference is documented in code:

- **Deterministic mock** — the completion `id` and `system_fingerprint` are
  Rust `std::collections::hash_map::DefaultHasher` (`SipHash-1-3`, zero keys)
  hashes over the *canonical* JSON form of the request (serde_json serialises
  object keys through a `BTreeMap`, i.e. sorted, with compact separators) plus
  the 8 native-endian bytes of the request `seed`. `app/services/serde_compat.py`
  re-implements both the canonical writer (including ryu float formatting as
  post-processed by serde_json) and the hash, so `tests/test_mock_determinism_cross_lang.py`
  can assert byte-identical output. Usage math is `max(chars ÷ 4, 1)` over the
  UTF-8 **byte** length (`Rust str::len`).
- **Token/cost math** — Python `int`s only, never floats. Overflow semantics
  mirror Rust's checked `u64` arithmetic: the tracker refuses to exceed
  `u64::MAX` and reports `requested_microcents = 18446744073709551615`, exactly
  like `budget.rs`.
- **Redaction** — the same 14 patterns, the same Shannon entropy gates
  (computed over the match ± a 32-byte window, on bytes), and the same
  leftmost-longest overlap resolution. Offsets are Rust byte offsets, and the
  regex engine used is `regex` (RE2-like semantics) with the `(?i)`/`(?m)`
  inline flags in the same positions Rust uses them.
- **Trace store** — in-memory only (no SQLite/Neon/Upstash: persistence adds
  I/O noise, per the plan) with the same composite cursor: base64 of
  `created_at_ms|id`, and the same `(created_at_ms, id)` ordering key.

## Out of scope (honest)

Live upstream forwarding (both proxies answer `501` without a key), streaming,
TLS, durable trace stores, and any axum-grade performance claim.

## Tests

```bash
python -m pytest -v
```