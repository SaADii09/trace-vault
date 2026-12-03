"""Pydantic request/response models mirroring the Rust proxy endpoint contracts.

These models ensure byte-identical JSON shapes between the Rust axum proxy
and the Python FastAPI proxy (plan §1.2, §1.6).  They are used for request
validation, response serialization, and test assertion on field shapes/types/defaults.
"""

from __future__ import annotations

from typing import Optional, List, Dict, Any

from pydantic import BaseModel, Field


# ---------------------------------------------------------------------------
# Message shape
# ---------------------------------------------------------------------------


class Message(BaseModel):
    role: str = Field(..., description="Message role: user, assistant, or system")
    content: Optional[str] = Field(None, description="Message content text")


# ---------------------------------------------------------------------------
# ChatCompletionRequest
# ---------------------------------------------------------------------------


class ChatCompletionRequest(BaseModel):
    model: Optional[str] = Field(
        None, description="Model name; defaults to the deterministic mock"
    )
    messages: List[Message] = Field(
        ..., description="List of chat messages (role + content)"
    )
    seed: Optional[int] = Field(
        None, description="Optional seed for deterministic id/fingerprint"
    )


# ---------------------------------------------------------------------------
# ChatCompletionChoice
# ---------------------------------------------------------------------------


class ChatCompletionChoice(BaseModel):
    index: int = Field(0, description="Choice index")
    message: Message = Field(..., description="Assistant message")
    finish_reason: str = Field("stop", description="Finish reason")


# ---------------------------------------------------------------------------
# ChatCompletionUsage
# ---------------------------------------------------------------------------


class ChatCompletionUsage(BaseModel):
    prompt_tokens: int = Field(..., ge=0, description="Number of prompt tokens")
    completion_tokens: int = Field(..., ge=0, description="Number of completion tokens")
    total_tokens: int = Field(
        ..., ge=0, description="Sum of prompt + completion tokens"
    )


# ---------------------------------------------------------------------------
# ChatCompletionResponse
# ---------------------------------------------------------------------------


class ChatCompletionResponse(BaseModel):
    id: str = Field(..., description="Completion id (chatcmpl-... or chatcmpl-mock-...)")
    object: str = Field("chat.completion", description="Response object type")
    created: int = Field(0, description="Unix epoch stamp (0 for mock)")
    model: str = Field(..., description="Model name used")
    system_fingerprint: str = Field(
        ..., description="Fingerprint of model build (fp_... hex)"
    )
    choices: List[ChatCompletionChoice] = Field(
        ..., description="List of completion choices"
    )
    usage: ChatCompletionUsage = Field(..., description="Token usage totals")


# ---------------------------------------------------------------------------
# TraceVaultMeta
# ---------------------------------------------------------------------------


class TraceVaultMeta(BaseModel):
    tenant: str = Field(..., description="Tenant identifier")
    model: str = Field(..., description="Model name")
    secret_matches_redacted: int = Field(
        0, ge=0, description="Count of secrets redacted in the payload"
    )
    prompt_tokens: int = Field(..., ge=0, description="Prompt token count")
    completion_tokens: int = Field(..., ge=0, description="Completion token count")
    total_cost_microcents: int = Field(
        0, ge=0, description="Total cost in micro-cents"
    )
    trace_id: str = Field(..., description="Trace record identifier")


# ---------------------------------------------------------------------------
# MCP JSON-RPC models
# ---------------------------------------------------------------------------


class McpJsonRpcRequest(BaseModel):
    jsonrpc: str = Field("2.0", description="JSON-RPC protocol version")
    method: str = Field(..., description="RPC method name")
    params: Optional[Dict[str, Any]] = Field(
        None, description="Method parameters (optional)"
    )
    id: Optional[Any] = Field(
        None, description="Request identifier (optional)"
    )


class McpJsonRpcError(BaseModel):
    code: int = Field(...,
                      description="Error code following JSON-RPC 2.0 convention")
    message: str = Field(..., description="Human-readable error message")
    data: Optional[Dict[str, Any]] = Field(
        None, description="Optional error data object"
    )


class McpJsonRpcResponse(BaseModel):
    jsonrpc: str = Field("2.0", description="JSON-RPC protocol version")
    result: Optional[Any] = Field(
        None, description="Result value (optional, set if no error)"
    )
    error: Optional[McpJsonRpcError] = Field(
        None, description="Error object (optional, set if failure)"
    )
    id: Optional[Any] = Field(
        None, description="Request id copied from the request (optional)"
    )


# ---------------------------------------------------------------------------
# Policy introspection shape (returned by GET /v1/policies)
# ---------------------------------------------------------------------------


class PolicyDescribe(BaseModel):
    step: str = Field(..., description="Proxy build step identifier")
    trace_store: Dict[str, Any] = Field(
        ..., description="Trace store backend information"
    )
    patterns: int = Field(
        0, ge=0, description="Number of compiled redaction patterns"
    )
    entropy_enabled: bool = Field(
        False, description="Whether entropy gating is active"
    )


# ---------------------------------------------------------------------------
# TraceRecord (internal shape, persisted to trace store)
# ---------------------------------------------------------------------------


class TraceRecord(BaseModel):
    id: str = Field(..., description="Unique trace record identifier")
    created_at: str = Field(
        ..., description="ISO-8601 creation timestamp"
    )
    tenant: str = Field(..., description="Tenant identifier")
    kind: str = Field(..., description="Kind of operation (e.g. chat.completions)")
    summary: str = Field(..., description="Human-readable operation summary")
    tracevault_meta: TraceVaultMeta = Field(
        ..., description="Embedded tracevault metadata block"
    )

    model_config = {
        # Allow ORM mode for deserialization from DB rows
        "from_attributes": True,
    }