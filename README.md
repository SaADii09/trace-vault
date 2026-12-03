# TraceVault

**Rust MCP/LLM Policy Firewall Proxy + Python Deterministic Trajectory Replay & Eval Harness + Next.js Flamegraph UI**

TraceVault sits in front of LLM and MCP tool endpoints as an ultra-low-latency Rust proxy that redacts/blocks secret leaks, unsafe shell tool calls, and token/budget overruns, logs structured execution traces, and feeds a Python deterministic trajectory replay & regression eval harness.

## Published Internet Benchmark Reference (Benchmark Target)
- **LiteLLM Python Proxy (v1.78+):** ~**8–12 ms p50** and **~30–45 ms p99** added proxy overhead under 1k–3k QPS load.
- **LiteLLM Rust Gateway Variant:** ~**0.66 ms p99** added overhead at 2,800+ req/s (~22 MB idle RAM).
- **TraceVault Goal:** Measure and publish real TraceVault Rust proxy overhead (`p50`/`p95`/`p99` ms + idle RSS MB) against an equivalent local Python FastAPI pass-through baseline (`benchmarks/results.json`) — never fabricate numbers.

## 100% Free Deployment Stack (Zero Credit Card)
- **Rust Policy Proxy (`services/proxy-rs`):** **Render** Free Web Service (Docker)
- **Python Trajectory Replay & Evals (`services/replay-py`):** **Hugging Face Spaces** (Docker CPU) or **Render**
- **Frontend Flamegraph & Policy Editor (`apps/web`):** **Vercel Hobby** or **Cloudflare Pages**
- **Persistence / Cache:** **Neon** Postgres + **Upstash** Redis (with SQLite/in-memory fallbacks)
- **Optional AWS Last:** `infra/aws-optional/` Terraform only

Start with [`AGENT_INSTRUCTIONS.md`](./AGENT_INSTRUCTIONS.md) and [`PROGRESS.json`](./PROGRESS.json).
