"""Real tests for C3: mock upstream determinism.

Mirrors the Rust test suite in services/proxy-rs/src/mock_upstream.rs:
- test_mock_deterministic_id
- test_mock_seed_variation
- test_mock_system_fingerprint
- test_mock_usage_follows_payload_size
- test_mock_echoes_last_user_message
"""

import json
import pytest

from app.services.mock_upstream import MockOpenAIUpstream, create_completion, _completion_id, _system_fingerprint, _prompt_tokens, _completion_tokens, _last_user_message


class TestMockDeterministicId:
    """Same request always produces the same id, across calls and instances."""

    def test_mock_deterministic_id(self):
        mock = MockOpenAIUpstream()
        body = {
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "hello deterministic world"}],
        }

        # The same request must always produce the same id, across repeated
        # calls and across fresh mock instances.
        first = mock.completion_id(body)
        for _ in range(10):
            assert mock.completion_id(body) == first, "id must be stable"
        assert MockOpenAIUpstream().completion_id(body) == first
        assert first.startswith("chatcmpl-mock-"), f"id keeps the OpenAI-ish prefix: {first}"

    def test_mock_deterministic_id_direct(self):
        """Test the lower-level _completion_id function directly."""
        body = {
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "hello deterministic world"}],
        }
        first = _completion_id(body, seed=0)
        for _ in range(10):
            assert _completion_id(body, seed=0) == first, "id must be stable"


class TestMockSeedVariation:
    """Different seeds embedded in the request must produce different ids;
    seed does not change content or usage."""

    def test_mock_seed_variation(self):
        mock = MockOpenAIUpstream()
        # No seed field in request
        body_no_seed = {
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
        }

        # Seed=0 embedded in request
        body_seed_0 = {
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
            "seed": 0,
        }

        # Seed=1 embedded in request
        body_seed_1 = {
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
            "seed": 1,
        }

        unseeded = mock.respond(body_no_seed)
        seed_zero = mock.respond(body_seed_0)
        seed_one = mock.respond(body_seed_1)

        # the explicit seed must move the id
        assert unseeded["id"] != seed_zero["id"], "the seed field must move the id"
        assert seed_zero["id"] != seed_one["id"], "different seeds must produce different ids"

        # A seed changes the identity, never the echoed content or usage.
        for other in [seed_zero, seed_one]:
            assert unseeded["system_fingerprint"] == other["system_fingerprint"], (
                "the fingerprint tracks model+prompt only"
            )
            assert unseeded["usage"] == other["usage"]
            assert unseeded["choices"][0]["message"]["content"] == other["choices"][0]["message"]["content"]

        # Same seed, same id.
        body_seed_1_again = {
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
            "seed": 1,
        }
        seed_one_again = mock.respond(body_seed_1_again)
        assert seed_one["id"] == seed_one_again["id"]


class TestMockSystemFingerprint:
    """System fingerprint tracks model+prompt only; seed does not change it."""

    def test_mock_system_fingerprint(self):
        mock = MockOpenAIUpstream()

        a = mock.respond({"model": "gpt-4o", "messages": [{"role": "user", "content": "prompt one"}]})
        b = mock.respond({"model": "gpt-4o", "messages": [{"role": "user", "content": "prompt one"}]})
        c = mock.respond({"model": "gpt-4o", "messages": [{"role": "user", "content": "prompt two"}]})
        other_model = mock.respond({
            "model": "gpt-4o-mini",
            "messages": [{"role": "user", "content": "prompt one"}],
        })

        # the same model+prompt must fingerprint identically
        assert a["system_fingerprint"] == b["system_fingerprint"], (
            "the same model+prompt must fingerprint identically"
        )
        # a different prompt must fingerprint differently
        assert a["system_fingerprint"] != c["system_fingerprint"], (
            "a different prompt must fingerprint differently"
        )
        # a different model must fingerprint differently
        assert a["system_fingerprint"] != other_model["system_fingerprint"], (
            "a different model must fingerprint differently"
        )

        # verify fp_ prefix and exact length
        for fingerprint in [a["system_fingerprint"], c["system_fingerprint"], other_model["system_fingerprint"]]:
            text = str(fingerprint)
            assert text.startswith("fp_"), f"fingerprint prefix: {text}"
            assert len(text) == 3 + 16, f"fp_ + 16 hex digits: {text}"

        # A seed embedded in the request changes the id, never the fingerprint.
        seeded = mock.respond({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "prompt one"}],
            "seed": 99,
        })
        assert seeded["system_fingerprint"] == a["system_fingerprint"], (
            "a seed changes the id, never the fingerprint"
        )


class TestMockUsageFollowsPayloadSize:
    """Usage numbers derive from payload sizes so the same input always produces the same totals."""

    def test_mock_usage_follows_payload_size(self):
        mock = MockOpenAIUpstream()
        body = {"model": "gpt-4o", "messages": [{"role": "user", "content": "x" * 4000}]}

        response = mock.respond(body)
        assert response["usage"]["prompt_tokens"] == 1000
        assert response["usage"]["completion_tokens"] == 1000
        assert response["usage"]["total_tokens"] == 2000

        # respond_with_usage with explicit token counts
        with_usage = mock.respond_with_usage("gpt-4o", "x", body, 7, 11)
        assert with_usage["usage"]["prompt_tokens"] == 7
        assert with_usage["usage"]["completion_tokens"] == 11
        assert with_usage["usage"]["total_tokens"] == 18


class TestMockEchoesLastUserMessage:
    """The assistant reply echoes the last user message."""

    def test_mock_echoes_last_user_message(self):
        mock = MockOpenAIUpstream()
        response = mock.respond({
            "model": "gpt-4o",
            "messages": [
                {"role": "system", "content": "you are helpful"},
                {"role": "user", "content": "first"},
                {"role": "assistant", "content": "sure"},
                {"role": "user", "content": "second and last"},
            ],
        })
        assert response["choices"][0]["message"]["content"] == "MOCK-REPLY: second and last"
        assert response["created"] == 0

        # A request with no user messages still answers, echoing nothing.
        no_user = mock.respond({"model": "gpt-4o", "messages": []})
        assert no_user["choices"][0]["message"]["content"] == "MOCK-REPLY: "
        assert no_user["usage"]["prompt_tokens"] == 1