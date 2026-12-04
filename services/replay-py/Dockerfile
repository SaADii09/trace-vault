# TraceVault replay-py — Python service image.
#
# Based on python:3.13-slim (matches pyproject.toml requires-python >=3.13).
# Installs the exact pinned dependencies from services/replay-py/pyproject.toml
# (fastapi==0.115.*, uvicorn[standard]==0.32.*, pydantic==2.10.*,
#  pydantic-settings==2.6.*, sqlalchemy==2.0.*, aiosqlite==0.20.*, httpx==0.28.*)
# and runs `uvicorn app.main:app --host 0.0.0.0 --port $PORT`.
#
# PORT mapping:
#   - uvicorn listens on $PORT (Render injects PORT). The app's Settings default
#     is REPLAY_PORT=8000 (app/config.py:27) but $PORT is honoured by the CMD.
#   - HEALTHCHECK probes $PORT/health (default 8000 locally; curl installed above).
#
# Build:  docker build -f services/replay-py/Dockerfile .   (context = REPO
#         ROOT, matching render.yaml's dockerContext: . — the COPY paths below
#         are repo-root-relative)
# Run:    docker run -p 8000:8000 trace-vault-replay

FROM python:3.13-slim

WORKDIR /app

# System deps: ca-certificates for TLS, curl for the HEALTHCHECK probe below
# (python:slim images ship neither).
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

# Pin Python to unbuffered stdout/stderr so logs stream to Render/HF.
ENV PYTHONUNBUFFERED=1
ENV PYTHONDONTWRITEBYTECODE=1

# Install pinned runtime dependencies from the service manifest.
COPY services/replay-py/pyproject.toml .
RUN pip install --no-cache-dir --upgrade pip \
    && pip install --no-cache-dir "fastapi==0.115.*" "uvicorn[standard]==0.32.*" \
        "pydantic==2.10.*" "pydantic-settings==2.6.*" \
        "sqlalchemy==2.0.*" "aiosqlite==0.20.*" "httpx==0.28.*"

# Copy the application package and golden fixtures.
COPY services/replay-py/app ./app
COPY services/replay-py/golden ./golden

# Default port (Render overrides via $PORT at deploy time).
ENV PORT=8000
EXPOSE 8000

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD curl -fsS http://127.0.0.1:${PORT:-8000}/health || exit 1

# Run uvicorn on 0.0.0.0:$PORT (Render injects PORT; locally defaults to 8000).
CMD sh -c 'uvicorn app.main:app --host 0.0.0.0 --port "${PORT:-8000}"'
