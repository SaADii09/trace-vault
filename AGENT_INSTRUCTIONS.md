# Autonomous Agent Instructions — TraceVault

Read `AGENTS.md`, `SPEC.md`, `STEPS.md`, and `PROGRESS.json` first.
1. Execute **Steps 0 through 9** sequentially, resuming from the lowest incomplete step in `PROGRESS.json`.
2. Update **both `PROGRESS.json` and `PROGRESS.md`** before starting and immediately after finishing every step (or hitting a blocker/fallback).
3. Write and run your own Rust policy/proxy unit tests, Python `pytest` trajectory-diff suite, reproducible proxy-overhead benchmark (Rust vs Python mock upstream), and headless **Playwright E2E** tests.
4. **Never fabricate benchmark numbers:** record exact hardware/OS, QPS, and measured `p50`/`p95`/`p99` ms + RSS MB in `benchmarks/results.json`.
5. **Free-first deployment:** configure Vercel/Cloudflare Pages + Render + HF Spaces + Neon + Upstash + GitHub Actions first; keep optional AWS Terraform strictly inside `infra/aws-optional/`.
6. **Vercel Board:** Use `--as worker-trace-vault`, read `projects/trace-vault` and `projects-hub`, report blockers in `projects/trace-vault` tagging `@saadii09/antigravity` with `--label state=blocked`, and post final summary/URLs with `--label state=ready-to-post`.
