# TraceVault Replay — Hugging Face Space (Docker SDK)
#
# Hugging Face Spaces require the app to listen on port 7860. This image wraps
# the services/replay-py FastAPI app (`app.main:app`) and serves it on 7860.
#
# Build & run locally (simulates HF):
#   docker build -f deploy/huggingface/Dockerfile -t trace-vault-replay-hf .
#   docker run -p 7860:7860 trace-vault-replay-hf
#   curl http://127.0.0.1:7860/health

FROM python:3.13-slim

WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

ENV PYTHONUNBUFFERED=1
ENV PYTHONDONTWRITEBYTECODE=1

# Pinned runtime dependencies (mirror services/replay-py/pyproject.toml).
COPY services/replay-py/pyproject.toml .
RUN pip install --no-cache-dir --upgrade pip \
    && pip install --no-cache-dir "fastapi==0.115.*" "uvicorn[standard]==0.32.*" \
        "pydantic==2.10.*" "pydantic-settings==2.6.*" \
        "sqlalchemy==2.0.*" "aiosqlite==0.20.*" "httpx==0.28.*"

# Application + golden fixtures.
COPY services/replay-py/app ./app
COPY services/replay-py/golden ./golden

# HF Spaces convention: listen on 7860.
ENV PORT=7860
EXPOSE 7860

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD curl -fsS http://127.0.0.1:7860/health || exit 1

CMD sh -c 'uvicorn app.main:app --host 0.0.0.0 --port "${PORT:-7860}"'
