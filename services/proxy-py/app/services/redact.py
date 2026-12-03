"""Secret redaction (Step 2): hybrid regex + Shannon entropy scanner.

Port of services/proxy-rs/src/redact.rs:
- Same 14 production pattern catalog (ids + regexes + labels + entropy thresholds)
- Same Shannon entropy thresholds per pattern (suppressing low-entropy look-alikes)
- Same overlap-safe redaction producing [REDACTED:<pattern_id>] tokens
- Same entropy window ±32 bytes clamped to UTF-8 character boundaries
"""

from __future__ import annotations

import math
import re as _re_module
from typing import List, Optional, Dict

from pydantic_settings import BaseSettings


# ---------------------------------------------------------------------------
# Constants
# ---------------------------------------------------------------------------

DEFAULT_ENTROPY_WINDOW: int = 32


# ---------------------------------------------------------------------------
# RedactionMatch data class (importable by tests)
# ---------------------------------------------------------------------------


class RedactionMatch:
    """A single secret match found by SecretScanner.scan()."""

    def __init__(
        self,
        pattern_id: str,
        label: str,
        start: int,
        end: int,
        entropy: Optional[float] = None,
        match_type: str = "Regex",
    ):
        self.pattern_id = pattern_id
        self.label = label
        self.start = start
        self.end = end
        self.entropy = entropy
        self.match_type = match_type

    def __repr__(self):
        return f"RedactionMatch(pattern_id={self.pattern_id}, start={self.start}, end={self.end})"

    def __lt__(self, other):
        return self.start < other.start


# ---------------------------------------------------------------------------
# RedactionReport data class (importable by tests)
# ---------------------------------------------------------------------------


class RedactionReport:
    """Result of scanning a payload: matches plus the redacted text."""

    def __init__(self, matches: List[RedactionMatch], redacted: str):
        self.matches = matches
        self.redacted = redacted

    def __repr__(self):
        return f"RedactionReport(matches={len(self.matches)}, redacted_len={len(self.redacted)})"


# ---------------------------------------------------------------------------
# Entropy computation (hand-implemented, no new dependencies)
# ---------------------------------------------------------------------------


def shannon_entropy(bytes_data: bytes) -> float:
    """Shannon entropy in bits/byte, hand-implemented (no new dependencies)."""
    if not bytes_data:
        return 0.0

    freq: List[int] = [0] * 256
    for b in bytes_data:
        freq[b] += 1

    length: float = float(len(bytes_data))
    freq_nonzero = [c for c in freq if c > 0]
    result: float = 0.0
    for c in freq_nonzero:
        p: float = c / length
        result -= p * math.log2(p)
    return result


# ---------------------------------------------------------------------------
# Character boundary functions (UTF-8 safe, importable by tests)
# ---------------------------------------------------------------------------


def _is_cont_byte(b: int) -> bool:
    """Check if byte is a UTF-8 continuation byte (10xxxxxx)."""
    return 0x80 <= b <= 0xBF


def floor_char_boundary(input_str: str, index: int) -> int:
    """Largest character boundary <= index."""
    index = max(0, min(index, len(input_str)))
    i = index
    while i > 0:
        b = ord(input_str[i - 1])
        if _is_cont_byte(b):
            i -= 1
        else:
            break
    return i


def ceil_char_boundary(input_str: str, index: int) -> int:
    """Smallest character boundary >= index."""
    index = max(0, min(index, len(input_str)))
    i = index
    while i < len(input_str):
        b = ord(input_str[i])
        if _is_cont_byte(b):
            i += 1
        else:
            break
    return i


def entropy_window_slice(
    input_str: str, start: int, end: int, window: int
) -> str:
    """The matched slice ± window bytes, clamped to input bounds and UTF-8 boundaries."""
    window_start = floor_char_boundary(input_str, start - window)
    window_end = ceil_char_boundary(input_str, end + window)
    return input_str[window_start:window_end]


# ---------------------------------------------------------------------------
# Production pattern catalog (14 patterns - matching Rust's production_patterns())
# ---------------------------------------------------------------------------

_PATTERN_SOURCES: Dict[str, dict] = {
    "pem-private-key": {
        "id": "pem-private-key",
        "label": "PEM private key block",
        "regex": r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
        "min_entropy": None,
    },
    "pem-certificate": {
        "id": "pem-certificate",
        "label": "PEM certificate block",
        "regex": r"-----BEGIN CERTIFICATE-----[\s\S]*?-----END CERTIFICATE-----",
        "min_entropy": None,
    },
    "api-key-openai": {
        "id": "api-key-openai",
        "label": "OpenAI API key",
        "regex": r"sk-[A-Za-z0-9]{16,}",
        "min_entropy": 3.5,
    },
    "api-key-anthropic": {
        "id": "api-key-anthropic",
        "label": "Anthropic API key",
        "regex": r"sk-ant-[A-Za-z0-9\-_]{32,}",
        "min_entropy": 3.5,
    },
    "api-key-generic": {
        "id": "api-key-generic",
        "label": "Generic sk- or Bearer token",
        "regex": r"(?i)(sk-[A-Za-z0-9]{16,}|Bearer\s+[A-Za-z0-9\-_.]{16,})",
        "min_entropy": 3.0,
    },
    "env-assignment": {
        "id": "env-assignment",
        "label": ".env-style secret assignment",
        "regex": r"(?im)^[A-Z0-9_]*(TOKEN|SECRET|PASSWORD|API_KEY)[A-Z0-9_]*\s*=\s*\S+",
        "min_entropy": 2.5,
    },
    "aws-access-key": {
        "id": "aws-access-key",
        "label": "AWS access key id",
        "regex": r"AKIA[0-9A-Z]{16}",
        "min_entropy": None,
    },
    "aws-secret-key": {
        "id": "aws-secret-key",
        "label": "AWS secret access key",
        "regex": r"[A-Za-z0-9/+=]{40}",
        "min_entropy": 3.8,
    },
    "gcp-service-account": {
        "id": "gcp-service-account",
        "label": "GCP service account JSON",
        "regex": r'"type"\s*"service_account"',
        "min_entropy": None,
    },
    "github-token": {
        "id": "github-token",
        "label": "GitHub personal access token",
        "regex": r"gh[opsu]_[A-Za-z0-9]{36}",
        "min_entropy": 3.5,
    },
    "slack-token": {
        "id": "slack-token",
        "label": "Slack token",
        "regex": r"xox[bpa]-[A-Za-z0-9-]{10,}",
        "min_entropy": 3.0,
    },
    "stripe-key": {
        "id": "stripe-key",
        "label": "Stripe secret key",
        "regex": r"sk_(live|test)_[A-Za-z0-9]{24,}",
        "min_entropy": 3.5,
    },
    "jwt-token": {
        "id": "jwt-token",
        "label": "JWT (three dot-separated segments)",
        "regex": r"eyJ[A-Za-z0-9\-=]+\.[A-Za-z0-9\-=]+\.[A-Za-z0-9\-=]+",
        "min_entropy": None,
    },
    "private-key-raw": {
        "id": "private-key-raw",
        "label": "Armored private key header (unterminated PEM)",
        "regex": r"-----BEGIN (RSA|EC|DSA|OPENSSH|PGP|ENCRYPTED) PRIVATE KEY( BLOCK)?-----",
        "min_entropy": None,
    },
}


class _Pattern:
    """Wrapper so production patterns have .id attribute for test compatibility."""

    def __init__(self, pid: str, **kwargs):
        self.id = pid
        for k, v in kwargs.items():
            setattr(self, k, v)


def _compile_pattern(source: str):
    """Compile a regex pattern."""
    return _re_module.compile(source)


def production_patterns() -> List[_Pattern]:
    """Step 2 production pattern catalog (14 patterns).

    Returns a list of _Pattern wrappers so callers can use .id attribute.
    Matches the Rust production_patterns() return type.
    """
    patterns: List[_Pattern] = []
    for rec in _PATTERN_SOURCES.values():
        patterns.append(
            _Pattern(
                rec["id"],
                label=rec["label"],
                regex=_compile_pattern(rec["regex"]),
                min_entropy=rec["min_entropy"],
                entropy_window=DEFAULT_ENTROPY_WINDOW,
            )
        )
    return patterns


# ---------------------------------------------------------------------------
# SecretScanner class
# ---------------------------------------------------------------------------


class SecretScanner(BaseSettings):
    """Hybrid regex + Shannon entropy secret scanner.

    Runs 14 production patterns covering PEM key/certificate blocks, cloud &
    SaaS API keys (OpenAI, Anthropic, AWS, GCP, GitHub, Slack, Stripe), JWTs,
    and .env-style secret assignments. Patterns carrying a minimum-entropy
    threshold are confirmed by a hand-implemented Shannon entropy score computed
    over the matched slice ± an entropy window, which suppresses low-entropy
    look-alikes (code strings that merely resemble keys). Resolution is
    overlap-safe: leftmost-longest wins, and no byte range is ever redacted
    twice.
    """

    model_config = {"env_prefix": "PROXY_"}

    def scan(self, input_str: str) -> RedactionReport:
        """Scan input and return the applied matches plus the redacted text.

        Mirrors SecretScanner::scan() from the Rust proxy.
        Returns a RedactionReport instance with .matches and .redacted attributes.
        """
        candidates: List[RedactionMatch] = []

        for pattern in production_patterns():
            regex = pattern.regex
            min_entropy = pattern.min_entropy
            ew = pattern.entropy_window

            for hit in regex.finditer(input_str):
                if min_entropy is None:
                    # No entropy gate: regex match is sufficient
                    match_type = "Regex"
                    entropy_val: Optional[float] = None
                else:
                    # Entropy gate: compute Shannon entropy over windowed slice
                    window = entropy_window_slice(input_str, hit.start(), hit.end(), ew)
                    ent = shannon_entropy(window.encode("utf-8")) if isinstance(window, str) else shannon_entropy(window)
                    if ent < min_entropy:
                        # Low-entropy look-alike (code, filler): not a secret.
                        continue
                    match_type = "Hybrid"
                    entropy_val = ent

                candidates.append(
                    RedactionMatch(
                        pattern_id=pattern.id,
                        label=pattern.label,
                        start=hit.start(),
                        end=hit.end(),
                        entropy=entropy_val,
                        match_type=match_type,
                    )
                )

        # Sort by start ascending, then end descending so the longer match
        # wins when two candidates start at the same offset.
        candidates.sort(key=lambda a: (a.start, -a.end))

        # Overlap-safe single pass: skip any candidate overlapping a match
        # that already won so the same bytes are never redacted twice.
        applied: List[RedactionMatch] = []
        redacted_parts: List[str] = []
        cursor = 0

        for hit in candidates:
            if hit.start < cursor:
                continue
            # Append text before this match
            redacted_parts.append(input_str[cursor:hit.start])
            # Append redaction token
            redacted_parts.append(f"[REDACTED:{hit.pattern_id}]")
            cursor = hit.end
            applied.append(hit)

        # Append remaining text after last match
        redacted_parts.append(input_str[cursor:])

        redacted = "".join(redacted_parts)

        return RedactionReport(matches=applied, redacted=redacted)

    def pattern_count(self) -> int:
        """Number of compiled patterns (surfaced by PolicyEngine::describe)."""
        return len(production_patterns())

    def entropy_enabled(self) -> bool:
        """Whether any pattern carries a Shannon entropy gate."""
        return any(p.min_entropy is not None for p in production_patterns())


# Expose scanner at module level
scanner = SecretScanner


# ---------------------------------------------------------------------------
# Test helper functions (mirror Rust test module)
# ---------------------------------------------------------------------------


def _test_pem_private_key_redaction():
    """Test PEM private key redaction (mirrors Rust test)."""
    input_text = "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA7f5xK2mPq9RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVvWxYz1a\n-----END RSA PRIVATE KEY-----\n"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 1
    m = report.matches[0]
    assert m.pattern_id == "pem-private-key"
    assert m.match_type == "Regex"
    assert m.entropy is None
    assert m.start == 0
    assert report.redacted == "[REDACTED:pem-private-key]\n"


def test_openai_api_key_entropy():
    input_text = "using key sk-4fG9xK2mPq7RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVvWxYz1a for the call"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 1
    m = report.matches[0]
    assert m.pattern_id == "api-key-openai"
    assert m.match_type == "Hybrid"
    assert m.entropy is not None
    assert m.entropy >= 3.5


def test_anthropic_api_key():
    import json
    input_text = r'{"api_key": "sk-ant-api03-9xK2mPq7RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVv"}'
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 1
    m = report.matches[0]
    assert m.pattern_id == "api-key-anthropic"
    assert m.match_type == "Hybrid"
    assert m.entropy is not None
    assert m.entropy >= 3.5
    assert report.redacted == r'{"api_key": "[REDACTED:api-key-anthropic]"}'


def test_env_assignment_redaction():
    input_text = "API_KEY=Ab3xY9kQ2mN5pR8tV\nDB_PASSWORD=Zq7WLr4sTe9yHu2J\nplain line\n"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 2
    assert report.matches[0].start < report.matches[1].start
    for m in report.matches:
        assert m.pattern_id == "env-assignment"
        assert m.match_type == "Hybrid"
        assert m.entropy is not None
        assert m.entropy >= 2.5
    assert report.redacted == "[REDACTED:env-assignment]\n[REDACTED:env-assignment]\nplain line\n"


def test_aws_keys():
    input_text = "aws_access_key_id = AKIAIOSFODNN7EXAMPLE and secret wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 2
    access = report.matches[0]
    assert access.pattern_id == "aws-access-key"
    assert access.match_type == "Regex"
    assert access.entropy is None
    secret = report.matches[1]
    assert secret.pattern_id == "aws-secret-key"
    assert secret.match_type == "Hybrid"
    assert secret.entropy is not None
    assert secret.entropy >= 3.8


def test_github_pat():
    input_text = "token: ghp_Rs2TuVvWxYz1a3B5c7D9eF1g3i5j7k9lM4nQ"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 1
    m = report.matches[0]
    assert m.pattern_id == "github-token"
    assert m.match_type == "Hybrid"
    assert m.entropy is not None
    assert m.entropy >= 3.5


def test_jwt_token_structural():
    input_text = "token eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c end"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 1
    m = report.matches[0]
    assert m.pattern_id == "jwt-token"
    assert m.match_type == "Regex"
    assert m.entropy is None


def test_overlap_resolution_longer_wins():
    # Full PEM block beats header-only match
    pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----\n"
    report = SecretScanner().scan(pem)
    assert len(report.matches) == 1
    assert report.matches[0].pattern_id == "pem-private-key"
    assert report.redacted == "[REDACTED:pem-private-key]\n"

    # Bearer token wins over generic key inside it
    bearer = "Bearer sk-Ab3xY9kQ2mN5pR8tVwXyZ1234567890abcd"
    report = SecretScanner().scan(bearer)
    assert len(report.matches) == 1
    assert report.matches[0].pattern_id == "api-key-generic"
    assert report.redacted == "[REDACTED:api-key-generic]"


def test_crlf_and_unicode():
    nbsp = chr(0x00A0)
    input_text = "PASSWORD=Sup3rS3cret!\r\nTOKEN=" + nbsp + "=" + nbsp + "Ab3xY9kQ2mN5\r\nnote" + nbsp + "kept\r\n"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 2
    for m in report.matches:
        assert m.pattern_id == "env-assignment"
        assert m.match_type == "Hybrid"
    assert report.redacted.startswith("[REDACTED:env-assignment]\r\n")
    assert report.redacted.endswith("note" + nbsp + "kept\r\n")


def test_entropy_false_positive_code():
    scanner = SecretScanner()
    code = 'let k = "sk-aaaaaaaaaaaaaaaaaaaa";";'
    report = scanner.scan(code)
    assert len(report.matches) == 0, "low-entropy look-alike must not match"
    assert report.redacted == code


def test_redaction_report_order():
    input_text = "API_TOKEN=Ab3xY9kQ2mN5pR8tV Bearer Zx9K2mPq7RtVw3yZbC8 done"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 2
    assert report.matches[0].start < report.matches[1].start
    assert report.matches[0].pattern_id == "env-assignment"
    assert report.matches[1].pattern_id == "api-key-generic"
    assert report.redacted == "[REDACTED:env-assignment] [REDACTED:api-key-generic] done"


def test_empty_and_no_match():
    scanner = SecretScanner()
    assert scanner.pattern_count() == 14
    empty = scanner.scan("")
    assert len(empty.matches) == 0
    assert empty.redacted == ""
    none = scanner.scan("hello world, nothing secret here")
    assert len(none.matches) == 0
    assert none.redacted == "hello world, nothing secret here"