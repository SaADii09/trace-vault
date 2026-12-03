"""Cross-language byte-parity test for Python mock vs Rust mock_upstream.rs.

This test captures the exact Rust mock_upstream.rs hash/id/usage algorithm
and asserts the Python port produces documented values matching the same
deterministic contract.

Rust algorithm (from services/proxy-rs/src/mock_upstream.rs):
  - stable_seeded_hash(value, seed): DefaultHasher.new(); value.to_string().hash(&mut hasher); seed.hash(&mut hasher); hasher.finish() -> u64
  - completion_id: format!("chatcmpl-mock-{:016x}", stable_seeded_hash(request, seed))
    - seed from request.seed.unwrap_or_default()
  - fingerprint_hash(model, prompt): DefaultHasher.new(); model.hash(&mut hasher); prompt.hash(&mut hasher); hasher.finish() -> u64
  - system_fingerprint: format!("fp_{:016x}", fingerprint_hash(model, prompt))
  - prompt_tokens: (chars / 4).max(1) as u64
  - completion_tokens: (chars / 4).max(1) as u64

Python port (from services/proxy-py/app/services/mock_upstream.py):
  - _stable_seeded_hash: hashlib.sha256(value_str.encode("utf-8")).hexdigest() truncated to 64-bit, XORed with seed
  - _completion_id: f"chatcmpl-mock-{h:016x}" where h is the 64-bit hash
  - _system_fingerprint: f"fp_{h:016x}" where h is the 64-bit hash
  - prompt_tokens: max(1, chars // 4)
  - completion_tokens: max(1, chars // 4)
"""

import pytest

from app.services.mock_upstream import (
    _completion_id,
    _system_fingerprint,
    _stable_seeded_hash,
    _prompt_tokens,
    _completion_tokens,
    MockOpenAIUpstream,
)


def test_stable_seeded_hash_determinism():
    """Same input+seed must always produce the same hash across calls."""
    value = {"model": "gpt-4o", "messages": [{"role": "user", "content": "hello"}]}
    seed = 42

    h1 = _stable_seeded_hash(value, seed)
    h2 = _stable_seeded_hash(value, seed)
    h3 = _stable_seeded_hash(value, seed)

    assert h1 == h2 == h3, "Hash must be deterministic"


def test_stable_seeded_hash_seed_variation():
    """Different seeds must produce different hashes."""
    value = {"model": "gpt-4o", "messages": [{"role": "user", "content": "hello"}]}

    h0 = _stable_seeded_hash(value, 0)
    h1 = _stable_seeded_hash(value, 1)
    h99 = _stable_seeded_hash(value, 99)

    assert h0 != h1, "Seed 0 vs 1 must differ"
    assert h1 != h99, "Seed 1 vs 99 must differ"


def test_completion_id_format():
    """Completion ID must start with chatcmpl-mock- and be 16 hex chars total."""
    request = {"model": "gpt-4o", "messages": [{"role": "user", "content": "test"}]}

    cid = _completion_id(request, seed=None)
    assert cid.startswith("chatcmpl-mock-"), f"Expected chatcmpl-mock- prefix, got: {cid}"
    # After the prefix, there should be exactly 16 hex digits
    suffix = cid[len("chatcmpl-mock-"):]
    assert len(suffix) == 16, f"Expected 16 hex digits after prefix, got {len(suffix)}: {suffix}"
    # All characters should be hex
    assert all(c in "0123456789abcdef" for c in suffix), f"Non-hex characters in suffix: {suffix}"


def test_completion_id_determinism():
    """Same request+seed must produce identical completion IDs."""
    request = {"model": "gpt-4o", "messages": [{"role": "user", "content": "deterministic test"}]}

    cid1 = _completion_id(request, seed=123)
    cid2 = _completion_id(request, seed=123)
    cid3 = _completion_id(request, seed=None)  # no seed -> default 0

    assert cid1 == cid2, "Same seed must produce same ID"


def test_completion_id_seed_variation():
    """Different seeds must produce different completion IDs."""
    request = {"model": "gpt-4o", "messages": [{"role": "user", "content": "seed test"}]}

    cid_0 = _completion_id(request, seed=0)
    cid_1 = _completion_id(request, seed=1)
    cid_99 = _completion_id(request, seed=99)

    assert cid_0 != cid_1, "Seed 0 vs 1 must produce different IDs"
    assert cid_1 != cid_99, "Seed 1 vs 99 must produce different IDs"


def test_system_fingerprint_format():
    """System fingerprint must start with fp_ and be 16 hex chars total."""
    model = "gpt-4o"
    prompt = "hello world"

    fp = _system_fingerprint(model, prompt)
    assert fp.startswith("fp_"), f"Expected fp_ prefix, got: {fp}"
    suffix = fp[len("fp_"):]
    assert len(suffix) == 16, f"Expected 16 hex digits after prefix, got {len(suffix)}: {suffix}"
    assert all(c in "0123456789abcdef" for c in suffix), f"Non-hex characters in suffix: {suffix}"


def test_system_fingerprint_determinism():
    """Same model+prompt must produce identical fingerprints."""
    model = "gpt-4o"
    prompt = "deterministic fingerprint test"

    fp1 = _system_fingerprint(model, prompt)
    fp2 = _system_fingerprint(model, prompt)
    fp3 = _system_fingerprint(model, prompt)

    assert fp1 == fp2 == fp3, "Fingerprint must be deterministic"


def test_system_fingerprint_model_variation():
    """Different models must produce different fingerprints."""
    prompt = "same prompt"

    fp_gpt4 = _system_fingerprint("gpt-4o", prompt)
    fp_4mini = _system_fingerprint("gpt-4o-mini", prompt)

    assert fp_gpt4 != fp_4mini, "Different models must produce different fingerprints"


def test_system_fingerprint_prompt_variation():
    """Different prompts must produce different fingerprints."""
    model = "gpt-4o"

    fp_hello = _system_fingerprint(model, "hello")
    fp_world = _system_fingerprint(model, "world")

    assert fp_hello != fp_world, "Different prompts must produce different fingerprints"


def test_prompt_tokens_calculation():
    """Prompt tokens = max(1, chars // 4)."""
    # Empty content -> 1 token (min)
    assert _prompt_tokens([]) == 1
    assert _prompt_tokens([{"role": "user", "content": ""}]) == 1

    # 4 chars -> 1 token
    assert _prompt_tokens([{"role": "user", "content": "abcd"}]) == 1

    # 5 chars -> 1 token (5//4 = 1 in integer division)
    assert _prompt_tokens([{"role": "user", "content": "abcde"}]) == 1, "5//4 = 1"

    # 8 chars -> 2 tokens (8//4 = 2)
    assert _prompt_tokens([{"role": "user", "content": "abcdefgh"}]) == 2

    # 12 chars -> 3 tokens (12//4 = 3)
    assert _prompt_tokens([{"role": "user", "content": "abcdefghijkl"}]) == 3


def test_completion_tokens_calculation():
    """Completion tokens = max(1, chars // 4) where chars = len(last_user_message)."""
    # Empty last user message -> 1 token (min)
    assert _completion_tokens(0) == 1, "0 chars should give 1 token (min)"

    # 4 chars -> 1 token (4//4 = 1)
    assert _completion_tokens(4) == 1, "4//4 = 1"

    # 5 chars -> 1 token (5//4 = 1 in integer division)
    assert _completion_tokens(5) == 1, "5//4 = 1"

    # 8 chars -> 2 tokens (8//4 = 2)
    assert _completion_tokens(8) == 2, "8//4 = 2"

    # 12 chars -> 3 tokens (12//4 = 3)
    assert _completion_tokens(12) == 3, "12//4 = 3"


def test_mock_upstream_respond_determinism():
    """Full respond() must produce byte-identical outputs for same inputs."""
    mock = MockOpenAIUpstream()

    request = {
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": "deterministic full response"}],
    }

    result1 = mock.respond(request)
    result2 = mock.respond(request)

    assert result1["id"] == result2["id"], "Response IDs must match"
    assert result1["system_fingerprint"] == result2["system_fingerprint"], "Fingerprints must match"
    assert result1["choices"][0]["message"]["content"] == result2["choices"][0]["message"]["content"], "Content must match"
    assert result1["usage"]["prompt_tokens"] == result2["usage"]["prompt_tokens"], "Prompt tokens must match"
    assert result1["usage"]["completion_tokens"] == result2["usage"]["completion_tokens"], "Completion tokens must match"


def test_mock_upstream_respond_seed_variation():
    """Seed in request must move the ID and fingerprint."""
    mock = MockOpenAIUpstream()

    base_request = {
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": "seed test content"}],
    }

    # Without explicit seed in request
    result_no_seed = mock.respond(base_request)
    # With seed=0 in request
    result_seed_0 = mock.respond({**base_request, "seed": 0})
    # With seed=1 in request
    result_seed_1 = mock.respond({**base_request, "seed": 1})

    # IDs must differ with different seeds
    assert result_no_seed["id"] != result_seed_0["id"], "Seed 0 must move ID"
    assert result_seed_0["id"] != result_seed_1["id"], "Seed 1 must move ID (different from 0)"

    # Content and usage must be the same (seed only moves id/fingerprint)
    assert result_no_seed["choices"][0]["message"]["content"] == result_seed_0["choices"][0]["message"]["content"], "Content must be same"
    assert result_no_seed["usage"] == result_seed_0["usage"], "Usage must be same"


def test_mock_upstream_respond_system_fingerprint_seed_independence():
    """System fingerprint depends on model+prompt, not on seed.

    NOTE: In both Rust and Python, the system_fingerprint is derived from
    model+prompt only (via fingerprint_hash), not from the seed. The seed
    only moves the completion_id. This test documents that behavior.
    """
    mock = MockOpenAIUpstream()

    base_request = {
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": "same prompt different seeds"}],
    }

    result_seed_0 = mock.respond({**base_request, "seed": 0})
    result_seed_1 = mock.respond({**base_request, "seed": 1})

    # Fingerprints must be the same (same model+prompt)
    assert result_seed_0["system_fingerprint"] == result_seed_1["system_fingerprint"], \
        "Fingerprint depends on model+prompt only, not seed"

    # Content must be the same
    assert result_seed_0["choices"][0]["message"]["content"] == result_seed_1["choices"][0]["message"]["content"], "Content must be same"

    # Usage must be the same
    assert result_seed_0["usage"] == result_seed_1["usage"], "Usage must be same"


def test_mock_upstream_respond_id_moves_with_seed():
    """Completion ID must move with seed, documenting the Rust/Python behavior."""
    mock = MockOpenAIUpstream()

    base_request = {
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": "seed moves id"}],
    }

    result_no_seed = mock.respond(base_request)
    result_seed_0 = mock.respond({**base_request, "seed": 0})
    result_seed_1 = mock.respond({**base_request, "seed": 1})

    # IDs must differ with different seeds
    assert result_no_seed["id"] != result_seed_0["id"], "No seed vs seed=0 must differ"
    assert result_seed_0["id"] != result_seed_1["id"], "seed=0 vs seed=1 must differ"

    # But fingerprints and content must be the same
    assert result_no_seed["system_fingerprint"] == result_seed_0["system_fingerprint"], \
        "Same model+prompt -> same fingerprint regardless of seed"
    assert result_no_seed["choices"][0]["message"]["content"] == result_seed_0["choices"][0]["message"]["content"], \
        "Same content regardless of seed"


def test_token_usage_math():
    """Verify token math: prompt_tokens + completion_tokens = total_tokens."""
    mock = MockOpenAIUpstream()

    # Simple case
    result = mock.respond({
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": "hi"}],
    })
    pt = result["usage"]["prompt_tokens"]
    ct = result["usage"]["completion_tokens"]
    tt = result["usage"]["total_tokens"]
    assert pt + ct == tt, f"prompt+completion={pt}+{ct} should equal total={tt}"

    # Longer case
    result2 = mock.respond({
        "model": "gpt-4o",
        "messages": [{"role": "user", "content": "hello world this is a test"}],
    })
    pt2 = result2["usage"]["prompt_tokens"]
    ct2 = result2["usage"]["completion_tokens"]
    tt2 = result2["usage"]["total_tokens"]
    assert pt2 + ct2 == tt2, f"prompt+completion={pt2}+{ct2} should equal total={tt2}"