"""Real tests for C2: proxy models — field shapes, types, and defaults."""

import pytest

from app.models.proxy import (
    ChatCompletionRequest,
    ChatCompletionResponse,
    ChatCompletionUsage,
    ChatCompletionChoice,
    Message,
    TraceVaultMeta,
    PolicyDescribe,
    TraceRecord,
    McpJsonRpcRequest,
    McpJsonRpcResponse,
    McpJsonRpcError,
)


class TestChatCompletionRequest:
    def test_minimal_request_validates(self):
        req = ChatCompletionRequest(messages=[Message(role="user", content="hello")])
        assert req.messages == [Message(role="user", content="hello")]
        assert req.model is None

    def test_request_with_model_and_seed(self):
        req = ChatCompletionRequest(
            model="gpt-4o",
            messages=[Message(role="user", content="test")],
            seed=42,
        )
        assert req.model == "gpt-4o"
        assert req.seed == 42

    def test_request_with_defaults(self):
        req = ChatCompletionRequest(messages=[Message(role="user", content="hi")])
        # model defaults to None (Rust default "mock" handled at handler level)
        assert req.model is None


class TestMessage:
    def test_message_minimal(self):
        m = Message(role="user")
        assert m.role == "user"
        assert m.content is None

    def test_message_with_content(self):
        m = Message(role="assistant", content="reply")
        assert m.content == "reply"


class TestChatCompletionChoice:
    def test_choice_defaults(self):
        c = ChatCompletionChoice(message=Message(role="assistant", content="done"))
        assert c.index == 0
        assert c.finish_reason == "stop"


class TestChatCompletionUsage:
    def test_usage_all_fields(self):
        u = ChatCompletionUsage(prompt_tokens=100, completion_tokens=50, total_tokens=150)
        assert u.prompt_tokens == 100
        assert u.completion_tokens == 50
        assert u.total_tokens == 150

    def test_usage_zero_tokens(self):
        u = ChatCompletionUsage(prompt_tokens=0, completion_tokens=0, total_tokens=0)
        assert u.prompt_tokens == 0


class TestChatCompletionResponse:
    def test_response_minimal(self):
        # Build a minimal response manually since id/fingerprint need values
        choices = [ChatCompletionChoice(
            message=Message(role="assistant", content="MOCK-REPLY: hi"),
        )]
        resp = ChatCompletionResponse(
            id="chatcmpl-mock-abcdef1234567890",
            object="chat.completion",
            created=0,
            model="gpt-4o",
            system_fingerprint="fp_abcdef1234567890",
            choices=choices,
            usage=ChatCompletionUsage(prompt_tokens=1, completion_tokens=1, total_tokens=2),
        )
        assert resp.id.startswith("chatcmpl-")
        assert resp.object == "chat.completion"
        assert resp.created == 0
        assert len(resp.choices) == 1
        assert resp.choices[0].message.content.startswith("MOCK-REPLY:")

    def test_response_with_choices(self):
        choices = [
            ChatCompletionChoice(
                index=0,
                message=Message(role="assistant", content="first"),
                finish_reason="stop",
            ),
            ChatCompletionChoice(
                index=1,
                message=Message(role="assistant", content="second"),
                finish_reason="stop",
            ),
        ]
        resp = ChatCompletionResponse(
            id="chatcmpl-mock-abcdef1234567890",
            object="chat.completion",
            created=0,
            model="gpt-4o",
            system_fingerprint="fp_abcdef1234567890",
            choices=choices,
            usage=ChatCompletionUsage(prompt_tokens=5, completion_tokens=3, total_tokens=8),
        )
        assert len(resp.choices) == 2
        assert resp.choices[0].index == 0
        assert resp.choices[1].index == 1
        assert resp.choices[0].finish_reason == "stop"


class TestTraceVaultMeta:
    def test_defaults(self):
        m = TraceVaultMeta(
            tenant="local",
            model="gpt-4o",
            prompt_tokens=10,
            completion_tokens=5,
            total_cost_microcents=123,
            trace_id="trace-abc123",
        )
        assert m.tenant == "local"
        assert m.model == "gpt-4o"
        assert m.secret_matches_redacted == 0  # default
        assert m.prompt_tokens == 10
        assert m.completion_tokens == 5
        assert m.total_cost_microcents == 123
        assert m.trace_id == "trace-abc123"

    def test_with_redacted(self):
        m = TraceVaultMeta(
            tenant="org-1",
            model="gpt-4o",
            prompt_tokens=50,
            completion_tokens=30,
            total_cost_microcents=5000,
            secret_matches_redacted=2,
            trace_id="trace-xyz789",
        )
        assert m.secret_matches_redacted == 2


class TestPolicyDescribe:
    def test_minimal(self):
        p = PolicyDescribe(step="3-axum-proxy", trace_store={"backend": "in_memory"})
        assert p.step == "3-axum-proxy"
        assert p.patterns == 0  # default
        assert p.entropy_enabled is False  # default

    def test_with_patterns(self):
        p = PolicyDescribe(
            step="3-axum-proxy",
            trace_store={"backend": "in_memory", "url": None},
            patterns=14,
            entropy_enabled=True,
        )
        assert p.patterns == 14
        assert p.entropy_enabled is True


class TestTraceRecord:
    def test_minimal(self):
        # TraceRecord requires id and created_at at minimum
        # full construction uses from_attributes / DB rows; test basic fields
        rec = TraceRecord(
            id="trace-abc123",
            created_at="2026-01-01T00:00:00Z",
            tenant="local",
            kind="chat.completions",
            summary="chat completion via mock",
            tracevault_meta=TraceVaultMeta(
                tenant="local",
                model="gpt-4o",
                prompt_tokens=10,
                completion_tokens=5,
                total_cost_microcents=123,
                trace_id="trace-abc123",
            ),
        )
        assert rec.id == "trace-abc123"
        assert rec.kind == "chat.completions"
        assert rec.tracevault_meta.model == "gpt-4o"

    def test_from_attributes_pattern(self):
        """Verify TraceRecord supports from_attributes for ORM deserialization."""
        rec = TraceRecord.model_validate(
            {
                "id": "trace-xyz",
                "created_at": "2026-01-01T00:00:00Z",
                "tenant": "org-1",
                "kind": "mcp.intercept",
                "summary": "mcp tool call intercepted",
                "tracevault_meta": {
                    "tenant": "org-1",
                    "model": "gpt-4o",
                    "prompt_tokens": 0,
                    "completion_tokens": 0,
                    "total_cost_microcents": 0,
                    "trace_id": "trace-xyz",
                },
            },
            from_attributes=True,
        )
        assert rec.id == "trace-xyz"
        assert rec.kind == "mcp.intercept"


class TestMcpJsonRpcRequest:
    def test_basic_request(self):
        req = McpJsonRpcRequest(method="tools/call", params={"name": "test"})
        assert req.jsonrpc == "2.0"
        assert req.method == "tools/call"
        assert req.params == {"name": "test"}
        assert req.id is None

    def test_request_with_id(self):
        req = McpJsonRpcRequest(method="initialize", id="req-1")
        assert req.id == "req-1"


class TestMcpJsonRpcError:
    def test_error_fields(self):
        err = McpJsonRpcError(code=-32601, message="Method not found")
        assert err.code == -32601
        assert err.message == "Method not found"
        assert err.data is None

    def test_error_with_data(self):
        err = McpJsonRpcError(
            code=-32600, message="Invalid request", data={"invalidParams": {}}
        )
        assert err.data == {"invalidParams": {}}


class TestMcpJsonRpcResponse:
    def test_response_with_result(self):
        resp = McpJsonRpcResponse(result={"status": "ok"}, id="req-1")
        assert resp.result == {"status": "ok"}
        assert resp.id == "req-1"
        assert resp.error is None

    def test_response_with_error(self):
        err = McpJsonRpcError(code=-32601, message="Method not found")
        resp = McpJsonRpcResponse(error=err, id="req-1")
        assert resp.error == err
        assert resp.result is None
        assert resp.id == "req-1"

    def test_response_no_fields(self):
        resp = McpJsonRpcResponse()
        assert resp.jsonrpc == "2.0"
        assert resp.result is None
        assert resp.error is None
        assert resp.id is None