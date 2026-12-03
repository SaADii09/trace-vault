"""TraceVault proxy middleware package."""

from app.middleware.trace_middleware import TraceMiddleware

__all__ = ["TraceMiddleware"]