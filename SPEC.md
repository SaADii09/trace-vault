# TraceVault — Technical Specification (`SPEC.md`)

## 1. Architecture
- **`services/proxy-rs` (Rust `axum` + `hyper`/`reqwest`):**
  - OpenAI-compatible + MCP JSON-RPC tool-call intercept proxy (`/health`, `/v1/chat/completions`, `/v1/mcp/intercept`, `/v1/traces`, `/v1/policies`).
  - Policy engine enforces: regex/entropy secret redaction (`API keys`, `PEM`, `.env`), shell/SQL denylist rules, and per-tenant integer token/cost ceiling enforcement (`u64` micro-cents, zero floats).
  - Supports deterministic local mock upstream (`CHRONOS_MOCK_UPSTREAM=true`) for zero-cost testing & load benchmarking.
- **`services/replay-py` (Python FastAPI):**
  - Deterministic trajectory replay & regression diffing (`/health`, `/replay/run`, `/replay/diff`) comparing golden tool-call traces against candidate prompt/policy versions + `pytest`.
- **`apps/web` (Next.js TypeScript):**
  - Trace Flamegraph Timeline, Policy Rule Tester, Rust vs. Python Proxy Overhead Chart, and Free-Tier Cold-Start Warm-Up Banner.
