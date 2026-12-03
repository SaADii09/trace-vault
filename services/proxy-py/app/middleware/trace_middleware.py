"""Latency-observing ASGI middleware for the TraceVault Python proxy.

The Rust axum proxy has no request middleware: it observes request handling
through ``tracing`` spans inside the handlers only. To keep the two
services' responses byte-identical (a hard parity requirement — see the
README) this middleware **never** touches the response: it does not add or
rewrite headers, never buffers, and it is a pure pass-through apart from
observing the wall-clock duration of each request.

That duration is exactly the number the Step 4 benchmark harness consumes,
so it is recorded on ``app.state.last_request_us`` for inspection and
logged at debug level, keeping the hot path free of any extra work.
"""

from __future__ import annotations

import logging
import time

from starlette.types import ASGIApp, Message, Receive, Scope, Send

logger = logging.getLogger("trace_vault.proxy.middleware")


class TraceMiddleware:
    """Pure ASGI middleware that times each request without altering it."""

    def __init__(self, app: ASGIApp) -> None:
        self.app = app

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        if scope["type"] != "http":
            # Lifespan and websocket traffic is forwarded untouched.
            await self.app(scope, receive, send)
            return

        started = time.perf_counter()
        try:
            await self.app(scope, receive, send)
        finally:
            elapsed_us = (time.perf_counter() - started) * 1_000_000.0
            app_state = scope.get("app")
            if app_state is not None:
                app_state.state.last_request_us = elapsed_us
            logger.debug(
                "%s %s observed in %.1f µs",
                scope.get("method"),
                scope.get("path"),
                elapsed_us,
            )


__all__ = ["TraceMiddleware"]