# TraceVault proxy-rs — multi-stage Docker build.
#
# Stage 1: build the release binary (rust:1.99-slim).
# Stage 2: slim debian runtime running the binary as a non-root user.
#
# PORT / PROXY_PORT mapping:
#   - The binary reads `PROXY_PORT` (src/main.rs:24, default 8080); it does NOT
#     read Render's injected `PORT`.
#   - Render injects `PORT` at runtime, so the CMD below copies `PORT` into
#     `PROXY_PORT` before exec'ing the binary (falling back to 8080 locally).
#   - `CHRONOS_MOCK_UPSTREAM=true` is set by default so the free tier needs no
#     OPENAI_API_KEY (mock deterministic upstream).
#   - `DATABASE_URL` is optional: omit for in-memory traces, or set to a SQLite
#     DSN WITH `?mode=rwc` (e.g. `DATABASE_URL=sqlite:tracevault.db?mode=rwc`)
#     for file persistence — without `?mode=rwc` sqlx silently falls back to
#     in-memory (see lib.rs footgun, PROGRESS Step 3 notes).
#
# Build:  docker build -f services/proxy-rs/Dockerfile .   (context = REPO ROOT,
#         matching render.yaml's dockerContext: . — the COPY paths below are
#         repo-root-relative)
# Run:    docker run -p 8080:8080 trace-vault-proxy

FROM rust:1.99-slim AS builder

WORKDIR /build

# System deps needed to compile the Rust release binary.
RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Copy manifest first for layer caching of dependency compilation.
COPY services/proxy-rs/Cargo.toml .
COPY services/proxy-rs/Cargo.lock* ./

# Copy sources and build the release binary (online: the builder image has no
# pre-populated cargo registry, so --offline would fail).
COPY services/proxy-rs/src ./src
RUN cargo build --release

# ---------------------------------------------------------------------------
# Runtime stage: debian-slim, non-root user.
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim

RUN groupadd -r tracevault && useradd -r -g tracevault -m tracevault

WORKDIR /app

# curl is only needed for the HEALTHCHECK probe; kept out of the builder image.
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /build/target/release/trace-vault-proxy /app/trace-vault-proxy

# Default configuration (overridable at deploy time).
ENV PROXY_PORT=8080
ENV CHRONOS_MOCK_UPSTREAM=true
ENV RUST_LOG=info

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8080/health || exit 1

USER tracevault

# Map Render's injected `PORT` into `PROXY_PORT` (the var the binary actually
# reads), then exec the binary as PID 1.
CMD sh -c 'export PROXY_PORT="${PORT:-8080}"; exec ./trace-vault-proxy'
