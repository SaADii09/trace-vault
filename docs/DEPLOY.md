# TraceVault — Free-First Deploy Guide (Step 9)

Zero-cost, zero-credit-card deployment of all three TraceVault components:

- **Web UI** (`apps/web`, Next.js 14.2.35) → **Vercel** (Hobby plan)
- **Policy proxy** (`services/proxy-rs`, Rust axum) → **Render** (free tier)
- **Trajectory replay** (`services/replay-py`, Python FastAPI) → **Render** (free tier), or optionally a **Hugging Face Space**

This guide describes the artifacts that exist in the repo today (`apps/web/vercel.json`,
`render.yaml`, `deploy/huggingface/`). It does **not** claim that any deployment has
been performed or tested; every step below is written for the operator who runs it.

> Read **§5 (CORS reality)** before choosing the `NEXT_PUBLIC_*` values in §4 — it is
> the one decision that determines whether the deployed UI actually works.

---

## 1. Architecture & Port Map

The project isolation map fixes one port per service locally; on the free-tier hosts
each service is reached over HTTPS (443) instead.

| Component | Source | Local port (isolation map) | Free-tier host | Public URL |
|---|---|---|---|---|
| Web UI — `apps/web` (Next.js) | `apps/web` | **3000** (root `.env.example` `WEB_PORT`) | Vercel Hobby | `https://<your-project>.vercel.app` |
| Policy proxy — `services/proxy-rs` (Rust axum) | `services/proxy-rs` | **8080** (`PROXY_PORT` default, `services/proxy-rs/src/main.rs:24`) | Render free web service `trace-vault-proxy` | `https://<service-url>.onrender.com` (assigned by Render; confirm in dashboard) |
| Replay — `services/replay-py` (FastAPI) | `services/replay-py` | **8000** (`REPLAY_PORT` default, `services/replay-py/app/config.py:27`) | Render free web service `trace-vault-replay` — *or* optional HF Space (listens on **7860** there, see §6) | `https://<service-url>.onrender.com` or `https://<your-space>.hf.space` |

Component boundaries (endpoints each service exposes):

- Proxy: `GET /health`, `POST /v1/chat/completions`, `POST /v1/mcp/intercept`,
  `GET /v1/traces`, `GET /v1/policies` (`services/proxy-rs/src/lib.rs:201-208`)
- Replay: `GET /health`, `POST /replay/run`, `POST /replay/diff`
- Web: the pages in `apps/web/src/app` call the two backends through the typed
  wrappers in `apps/web/src/lib/api.ts`.

**Cost posture:** Vercel Hobby, Render free web services, and HF free Spaces all run
without a payment method. With `CHRONOS_MOCK_UPSTREAM=true` (the proxy's default,
`services/proxy-rs/src/main.rs:30`) no `OPENAI_API_KEY` is required anywhere — the
whole stack is runnable at $0 with deterministic mock data.

---

## 2. Prerequisites

- The GitHub repository (pushed): `https://github.com/SaADii09/trace-vault`
- A Vercel account (email or GitHub sign-in; Hobby plan needs no card)
- A Render account (free; needs no card)
- *Optional:* a Hugging Face account (for the HF Space variant of replay, §6)
- Nothing else — no custom domains, no paid databases. Trace persistence is
  **optional** and covered in §8.1.

---

## 3. Backends on Render (free tier)

The Render blueprint `render.yaml` (repo root) defines both backend services. It is
the single source of truth for their names, plans, Dockerfile paths, and env keys —
this section only walks through applying it and sets expectations for the free tier;
do not duplicate or edit it here.

1. In the Render dashboard choose **New → Blueprint** and select the
   `SaADii09/trace-vault` repository (branch `main`). Render reads `render.yaml`
   and shows the two services it will create: `trace-vault-proxy` and
   `trace-vault-replay` (both `type: web`, `plan: free`, `healthCheckPath: /health`).
2. Apply the blueprint (dashboard flow, or `render blueprint deploy` with the Render
   CLI, as noted in the `render.yaml` header). First builds take a while — the proxy
   compiles Rust in Docker.
3. Note the public URL Render assigns each service (`*.onrender.com`). You will paste
   these into the Vercel env vars in §4 and/or the same-origin rewrite in §5.

**Env vars:** the blueprint sets only non-secret operational vars
(`CHRONOS_MOCK_UPSTREAM=true`, `RUST_LOG=info`, `PYTHONUNBUFFERED=1`,
`REPLAY_LOG_LEVEL`, `REPLAY_GOLDEN_TRAJECTORIES_DIR`, `REPLAY_DIFF_THRESHOLD`).
`DATABASE_URL` is deliberately **not** set — omit it and the proxy runs on the
in-memory trace store (the free-tier default; see §8.1 before adding it).

**Free-tier caveats (confirm at deploy time — Render adjusts these periodically):**

- **Spin-down:** free web services sleep after roughly 15 minutes without traffic;
  the next request pays a cold-start delay while the container restarts.
- **The UI already mitigates this:** the `ColdStartBanner`
  (`apps/web/src/components/ColdStartBanner.tsx`) pings both backends' `/health`
  endpoints — first ping ~1.5 s after page load, then every 5 minutes with
  exponential backoff to 30 minutes, paused while the tab is hidden. Keep the
  TraceVault tab open and the backends stay warm; the banner shows per-service
  **warm / cold / unreachable** status plus latency, with a manual **Ping now**.
- **Hours:** Render's free instance hours are pooled per account per month; two
  always-awake services plus experiments can approach the cap. If a service fails
  to start late in a month, check the hours balance first.
- **No persistent disk** on free web services — anything written to the container
  filesystem (e.g. a SQLite file) does not survive restarts/spin-downs (§8.1).
- **Health checks:** both services expose `GET /health` and the blueprint wires it
  as Render's health check path — Render treats a service as up only while
  `/health` answers, so a failing `/health` surfaces in the dashboard rather than
  as silent unreachability.

---

## 4. Web UI on Vercel (Hobby)

`apps/web/vercel.json` pins the framework (`nextjs`), the install/build commands
(`npm ci` + `npm run build` against the committed `apps/web/package-lock.json`), and
three standard security headers (`X-Content-Type-Options: nosniff`,
`X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`).
It intentionally contains **no environment variable values** — those live in the
Vercel dashboard. It does not override anything from `apps/web/next.config.js`
(`output: "standalone"` stays; Vercel's Next.js builder handles standalone output
natively, and the rewrites in that file are dev-only — see §5).

1. **Import the repo:** Vercel dashboard → *Add New → Project* → import
   `SaADii09/trace-vault`.
2. **Set the Root Directory to `apps/web`.** This is a monorepo; `apps/web` has its
   own `package.json` / `package-lock.json` (there is no root npm workspace), so all
   Vercel settings — including `apps/web/vercel.json` — apply from that directory.
3. **Framework preset:** Next.js is auto-detected and pinned by `vercel.json`
   (`"framework": "nextjs"`). Build (`npm run build`) and output need no changes.
4. **Node version:** the repo pins `engines.node >= 26` for *local* development
   (`apps/web/package.json:8`); Vercel's build image does not offer a Node 26 line.
   In *Project Settings → General → Node.js Version* select the newest available
   line (22.x at the time of writing — verify the menu in the dashboard). Next.js
   14.2 requires Node ≥ 18.17, so that line is compatible; the `engines` pin may
   produce an `EBADENGINE` warning during install but does not block the build
   (`engine-strict` is not enabled).
5. **Environment variables** (Project Settings → Environment Variables). Both are
   consumed by `apps/web/src/lib/api.ts:20-23` and are **inlined at build time**
   (`NEXT_PUBLIC_*`), so set them *before* the first deploy — or redeploy after
   changing them; editing without a redeploy does nothing for the browser bundle:

   | Variable | Value | Notes |
   |---|---|---|
   | `NEXT_PUBLIC_PROXY_URL` | the deployed proxy URL — or a same-origin base per §5 (recommended) | Unset default is `http://localhost:8080` (`api.ts:21`), which never works on Vercel. |
   | `NEXT_PUBLIC_REPLAY_URL` | the deployed replay URL — or a same-origin base per §5 (recommended) | Unset default is `http://localhost:8000` (`api.ts:23`). |

   No other env vars are required for the web app. (`VERCEL_PROJECT_ID` /
   `VERCEL_ORG_ID` from the root `.env.example` are only needed for CLI-linked
   deploys; the dashboard import flow does not use them.)
6. **Deploy.** The build runs `npm ci && npm run build` in `apps/web` and Vercel
   serves the app at `https://<your-project>.vercel.app`.
7. **Analytics:** `@vercel/analytics` is already wired in
   `apps/web/src/app/layout.tsx` (`<Analytics />`); on Vercel it starts collecting
   automatically once deployed (no env var; toggle it in Project Settings →
   Analytics if you do not want it). Outside Vercel it is a no-op.

---

## 5. CORS reality — read before choosing the `NEXT_PUBLIC_*` values

**Fact, verified in source:** neither backend sends any CORS headers. The Rust proxy
has no CORS middleware (no `tower-http`/`CorsLayer` in `services/proxy-rs/Cargo.toml`,
no `Access-Control` code anywhere in `services/`), and the FastAPI replay service
adds no `CORSMiddleware`. The only same-origin bridge that exists today is the
**dev-only** rewrite pair in `apps/web/next.config.js:14-30`
(`/api/proxy/:path*` → `:8080`, `/api/replay/:path*` → `:8000`, active only while
`NODE_ENV === "development"`) — which is exactly how the Playwright E2E suite stays
same-origin (`apps/web/playwright.config.ts:52-53`). **Those rewrites do not exist
in production builds.**

Consequence: if you point `NEXT_PUBLIC_PROXY_URL` / `NEXT_PUBLIC_REPLAY_URL` at the
bare `*.onrender.com` URLs, the **browser will block every request** — the proxy
answers no preflight and no `Access-Control-Allow-Origin`. The UI pages will render
their error/empty states and the ColdStartBanner will show both services as
**unreachable**, even though `curl https://…onrender.com/health` works fine.
(The browser's failed preflight `OPTIONS` requests do still reach the service, so
this misconfiguration incidentally keeps it awake — that is a bug-shaped accident,
not a warming strategy.)

Pick **one** of these concrete options:

1. **Same-origin paths via Vercel rewrites (config-only, recommended).** Add a
   production rewrite pair to `apps/web/vercel.json` once the Render URLs are known,
   e.g.:

   ```json
   "rewrites": [
     { "source": "/api/proxy/:path*",  "destination": "https://<your-proxy-url>.onrender.com/:path*" },
     { "source": "/api/replay/:path*", "destination": "https://<your-replay-url>.onrender.com/:path*" }
   ]
   ```

   (Use the real URLs Render assigned — they are not invented here.) Then set
   `NEXT_PUBLIC_PROXY_URL=https://<your-project>.vercel.app/api/proxy` and
   `NEXT_PUBLIC_REPLAY_URL=https://<your-project>.vercel.app/api/replay` in the
   dashboard. The browser stays on the Vercel origin; Vercel's edge proxies to
   Render server-side, where CORS does not apply. The shape mirrors the dev
   rewrites already proven by the Playwright suite. Verify external-destination
   rewrites against Vercel's current docs when you do this; they are not included
   in the committed `vercel.json` because the destinations are operator-specific
   and unknown until first deploy. This is the "tiny same-origin proxy" option:
   here the proxy is Vercel's edge itself.

2. **Add CORS at the services (source change, not shipped today).** Give the proxy
   a `tower-http` `CorsLayer` (a new dependency for `services/proxy-rs`) and the
   replay service FastAPI's `CORSMiddleware`, each restricted to the Vercel origin.
   Then the bare `*.onrender.com` URLs work directly as the `NEXT_PUBLIC_*` values.
   Honest caveat: neither is wired in this repo as committed — this requires a code
   change and a fresh review/test cycle; it also means trusting the services to be
   browser-reachable cross-origin from then on.

3. **Server-side fetching (larger code change).** Move the browser fetches into
   Next.js server components or route handlers so requests originate from the
   Vercel server. Accurate but not free: the flamegraph/policy-tester pages are
   client components today (`"use client"` + live `fetch`), so this is a
   rearchitecture of the data flow, not a config tweak.

Option 1 is the cheapest correct path; options 2 and 3 are legitimate follow-ups,
not quick fixes.

---

## 6. Optional: replay on a Hugging Face Space instead of Render

`deploy/huggingface/` (the `Dockerfile` + its `README.md`) packages
`services/replay-py` as an HF **Docker-SDK** Space on the free CPU tier. The Space
listens on port **7860** (HF's routing requirement) instead of the local 8000. If
you host replay there, set `NEXT_PUBLIC_REPLAY_URL` to the Space URL
(`https://<your-space>.hf.space`) — subject to exactly the same §5 CORS decision.
Free Spaces also spin down when idle; the ColdStartBanner warms them the same way.
See `deploy/huggingface/README.md` for the Space-creation steps — they are not
duplicated here.

---

## 7. Local development quickstart

One command starts all three services with the isolation-map ports:

```bash
bash scripts/dev.sh          # Ctrl+C stops all three
bash scripts/dev.sh --dry-run  # print the exact commands without starting
```

- proxy → `cargo run` in `services/proxy-rs` on **:8080**
  (`CHRONOS_MOCK_UPSTREAM=true`, `PROXY_PORT=8080`, `RUST_LOG=info`)
- replay → `uvicorn app.main:app` in `services/replay-py` on **:8000**
- web → `npm run dev` in `apps/web` on **:3000** (plain `next dev`; **never**
  `next dev --turbo` — Turbopack is deliberately avoided for Node 26 + Next 14.2,
  see the comment at the top of `apps/web/next.config.js`)
- stdout/stderr per service → `logs/proxy.log`, `logs/replay.log`, `logs/web.log`
- The script sources a repo-root `.env` when present (copy from `.env.example`).
- In dev, the `next.config.js` rewrites make the UI same-origin, so point the web
  app at `NEXT_PUBLIC_PROXY_URL=http://localhost:3000/api/proxy` /
  `NEXT_PUBLIC_REPLAY_URL=http://localhost:3000/api/replay` (the values the
  Playwright configuration inlines). The direct `http://localhost:8080` /
  `http://localhost:8000` values from `apps/web/.env.example` are fine for
  `curl`-ing the services, but **not** for the browser — cross-origin browser
  fetches are CORS-blocked locally for exactly the same reason as in §5.

**Windows note:** `scripts/dev.sh` is bash — from PowerShell run
`bash scripts/dev.sh` (Git Bash or WSL is required; this is stated in the script
header). The script kills its direct children on Ctrl+C, but a grandchild spawned
by `cargo run` may occasionally need manual cleanup on Windows.

Single-service loops, if you prefer:

```bash
cd apps/web && npm run dev            # web on :3000
cd services/replay-py && python -m uvicorn app.main:app --host 0.0.0.0 --port 8000
cd services/proxy-rs && cargo run     # PROXY_PORT=8080 by default
```

---

## 8. Recorded follow-ups (do not lose these)

### 8.1 SQLite footgun — `?mode=rwc` or know you are in-memory

Recorded in `PROGRESS.json` (Step 3 notes): the proxy opens `DATABASE_URL` via
`sqlx`, whose SQLite driver does **not** create a missing database file by default.
So `DATABASE_URL=sqlite:tracevault.db` (no query params) fails to open, and
`AppState::open_sqlx_store` catches the failure and **silently falls back to the
in-memory trace store** (`services/proxy-rs/src/lib.rs:144-169`) — the only trace is
a `tracing::warn!` line at startup. Traces then evaporate on every restart, and the
operator may believe a file-backed store is live when it is not.

- To actually persist to a SQLite file, set
  `DATABASE_URL=sqlite:tracevault.db?mode=rwc` (create-or-open).
- On **Render free tier** there is no persistent disk, so even `?mode=rwc` data is
  wiped at every spin-down/restart — the blueprint therefore omits `DATABASE_URL`
  and runs in-memory **knowingly**. For durable free-tier traces the honest options
  are a serverless Postgres (e.g. Neon, whose `DATABASE_URL` the proxy already
  accepts — the store supports SQLite and Postgres dialects) or the Upstash REST
  store behind the `upstash` feature flag. Secrets like these are set in the Render
  dashboard, never in `render.yaml` or git.
- **How to verify which store is actually live:** `GET /health` (and `GET
  /v1/policies`) report the backend — `"trace_store": "in_memory"` vs
  `"sqlite"`/`"postgres"` (`services/proxy-rs/src/lib.rs:233-241`). Check this
  immediately after any deploy that sets `DATABASE_URL`.

### 8.2 Next.js 14.2.x security-EOL line

Recorded in `PROGRESS.json` (Step 1 notes): the repo already bumped
`next` 14.2.15 → 14.2.35 for the 2025-12-11 security update (nine advisories
resolved, including a critical auth bypass). The remaining advisories against the
14.2 line are inherent to Next.js 14.x, which is at security end-of-life — they
cannot be fixed by a patch bump. **Planned follow-up:** a major migration to
Next.js ≥ 15.5.29 (React 19, async APIs, lint/typecheck re-validation), tracked as
a future step; do not treat the current 14.2.35 pin as a long-term security
posture.

---

## 9. Post-deploy verification checklist

Run these when *you* deploy (this guide makes no claim that they have been run):

- [ ] `curl https://<proxy-url>/health` → `{"status":"ok","service":"trace-vault-proxy","mock_upstream":true,…}` and note the `trace_store` value (§8.1)
- [ ] `curl https://<replay-url>/health` → `{"status":"ok",…}`
- [ ] Open the Vercel URL: the ColdStartBanner shows both services **warm** (this also proves the §5 CORS choice works — on a CORS-broken setup it shows **unreachable** while both `/health` curls succeed)
- [ ] Flamegraph page lists traces (`GET /v1/traces` through the chosen base URL); policy tester returns a live verdict from `POST /v1/mcp/intercept`
- [ ] Render dashboard: both services green on the `/health` check; note the free-tier hours remaining
