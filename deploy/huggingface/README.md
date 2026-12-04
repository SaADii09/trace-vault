# TraceVault Replay — Hugging Face Space (Docker SDK)

This directory configures the TraceVault Python replay service
(`services/replay-py`) as a Hugging Face Space using the **Docker SDK**.

## How to create the Space

1. On Hugging Face, create a new Space:
   - SDK: **Docker**
   - Visibility: Public (or Private)
   - Hardware: Free tier (CPU basic)

2. Push the contents of this folder (plus the `services/replay-py` app and
   `golden` fixtures) to the Space's git repository, or upload the files
   directly through the HF UI.

3. HF Spaces require the app to listen on **port 7860**. This Dockerfile sets
   `PORT=7860` and runs `uvicorn app.main:app --host 0.0.0.0 --port 7860`.

4. The Space builds the image and exposes `https://<your-space>.hf.space/`.
   Endpoints:
   - `GET /health`
   - `POST /replay/run`
   - `POST /replay/diff`

## Port convention

HF Spaces route external traffic to port 7860 inside the container. The
replay app's `Settings` default is `REPLAY_PORT=8000`
(`services/replay-py/app/config.py:27`), so this Space overrides it via
`PORT=7860` (honoured by the uvicorn CMD). Do not change this to another
port — HF will not route traffic correctly.

## Free-tier notes

- HF free Spaces may spin down after inactivity (cold start on first request).
- No persistent disk: golden trajectories are baked into the image at build
  time (read-only). Trajectory state is not persisted across restarts.
- No secrets required: the replay service needs no API keys to run.

## Files

- `Dockerfile` — builds the replay service image, listens on 7860.
- `README.md` — this file.

## Source

Replay service source: `services/replay-py/` (FastAPI, `app.main:app`).
