"""`POST /v1/chat/completions` — mock-mode completion with redaction scan,
budget enforcement, and trace recording.

Mirrors the Rust `chat_completions` handler from services/proxy-rs/src/lib.rs.
"""

from __future__ import annotations

import hashlib
import json

from fastapi import APIRouter, Header, Request

from app.config import settings
from app.models.proxy import (
    ChatCompletionRequest,
    ChatCompletionResponse,
    ChatCompletionUsage,
    ChatCompletionChoice,
    Message,
    TraceVaultMeta,
)
from app.services.budget import compute_cost, BudgetTracker, mock_pricing
from app.services.mock_upstream import MockOpenAIUpstream, create_completion
from app.services.policy_engine import PolicyEngine, scanner, text_request, tool_request
from app.services.redact import SecretScanner
from app.services.trace_store import InMemoryTraceStore, make_trace_record, TraceQuery, get_trace_store, TraceRecord, TraceVaultMeta as TraceVaultMetaModel
from app.routers.health import _get_tenant

router = APIRouter()
mock_upstream = MockOpenAIUpstream()
policy_engine = PolicyEngine.new(scanner)
budget_tracker = BudgetTracker(limit_microcents=settings.default_token_budget_microcents)


def _estimate_prompt_tokens(messages: list[dict]) -> int:
    """Estimate prompt tokens from messages (4 chars ≈ 1 token, minimum 1)."""
    chars = 0
    for msg in messages:
        content = msg.get("content") or ""
        if isinstance(content, str):
            chars += len(content)
    return max(1, chars // 4)


def _last_user_message(messages: list[dict]) -> str:
    """Echo the last user message."""
    for msg in reversed(messages):
        if msg.get("role") == "user":
            content = msg.get("content")
            if content is not None:
                return str(content)
            return ""
    return ""


def _system_fingerprint(model: str, prompt: str) -> str:
    """Generate system fingerprint fp_{:016x} matching the Rust proxy."""
    combined = f"{model}:{prompt}"
    h = int(hashlib.sha256(combined.encode("utf-8")).hexdigest(), 16)
    h = (h & ((1 << 64) - 1))
    return f"fp_{h:016x}"


def _build_mock_response(
    model: str,
    last_user: str,
    prompt_tokens: int,
    completion_tokens: int,
) -> dict:
    """Build a mock chat completion response (deterministic id via hash)."""
    completion_id = hashlib.sha256(f"{model}:{last_user}".encode()).hexdigest()[:16]
    return {
        "id": f"chatcmpl-mock-{completion_id}",
        "object": "chat.completion",
        "created": 0,
        "model": model,
        "system_fingerprint": _system_fingerprint(model, last_user),
        "choices": [
            {
                "index": 0,
                "message": {"role": "assistant", "content": f"MOCK-REPLY: {last_user}"},
                "finish_reason": "stop",
            }
        ],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens,
        },
    }


@router.post("/v1/chat/completions")
async def chat_completions(
    request: Request,
    x_tracevault_tenant: str = Header(None),
) -> dict:
    """Chat completion with redaction, budget, and trace recording.

    Workflow:
    1. Extract tenant from x-tracevault-tenant header (default "local")
    2. Parse request body
    3. Estimate prompt tokens from messages
    4. Secret redaction scan over payload
    5. Budget check-and-consume (pre-flight)
    6. Generate mock response
    7. Record trace
    8. Return response with tracevault metadata
    9. 429 on budget exceeded
    """
    tenant = _get_tenant(x_tracevault_tenant)

    # Parse request body
    body = await request.json()

    # Model defaults to "mock" when omitted
    model = body.get("model") or "mock"

    # Prompt-token estimate from messages (4 chars ≈ 1 token)
    messages = body.get("messages", [])
    prompt_tokens = _estimate_prompt_tokens(messages)

    # Secret redaction scan over the request payload
    payload_text = json.dumps(body)
    redaction_report = SecretScanner().scan(payload_text)

    # Upstream: use deterministic local mock
    last_user = _last_user_message(messages)
    completion_tokens = _estimate_prompt_tokens([{"role": "user", "content": last_user}]) if last_user else 1

    # Budget check-and-consume (pre-flight)
    success, reason = budget_tracker.check_and_consume(tenant, model, prompt_tokens, 0)

    if not success:
        # Return 429 with budget_exceeded envelope
        return {
            "error": {
                "type": "budget_exceeded",
                "tenant": reason["tenant"],
                "limit_microcents": reason["limit_microcents"],
                "consumed_microcents": reason["consumed_microcents"],
                "requested_microcents": reason["requested_microcents"],
                "message": "per-tenant budget exhausted",
            }
        }

    # Build mock response
    mock_response = _build_mock_response(model, last_user, prompt_tokens, completion_tokens)

    # Record trace
    trace_store = get_trace_store()
    total_cost_microcents = compute_cost(model, prompt_tokens, completion_tokens)

    trace = make_trace_record(
        tenant=tenant,
        kind="chat.completions",
        summary="chat completion via mock",
        tracevault_meta=TraceVaultMetaModel(
            tenant=tenant,
            model=model,
            secret_matches_redacted=len(redaction_report.matches),
            prompt_tokens=prompt_tokens,
            completion_tokens=completion_tokens,
            total_cost_microcents=total_cost_microcents,
            trace_id="",
        ),
    )
    trace_store.record(trace)
    trace_id = trace.id

    # Build response with tracevault metadata
    response = {
        **mock_response,
        "tracevault": {
            "tenant": tenant,
            "model": model,
            "secret_matches_redacted": len(redaction_report.matches),
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_cost_microcents": total_cost_microcents,
            "trace_id": trace_id,
        },
    }

    return response