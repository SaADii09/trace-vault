"""Real tests for C4: redaction scanner - per-pattern match, entropy, overlap resolution,
unicode/CRLF cases.

Mirrors the Rust test suite in services/proxy-rs/src/redact.rs.
"""

import pytest

from app.services.redact import (
    RedactionMatch,
    RedactionReport,
    shannon_entropy,
    floor_char_boundary,
    ceil_char_boundary,
    entropy_window_slice,
    production_patterns,
    SecretScanner,
    DEFAULT_ENTROPY_WINDOW,
)


class TestRedactionMatch:
    def test_defaults(self):
        m = RedactionMatch(pattern_id="test-id", label="test-label", start=0, end=5)
        assert m.pattern_id == "test-id"
        assert m.label == "test-label"
        assert m.start == 0
        assert m.end == 5
        assert m.entropy is None
        assert m.match_type == "Regex"


class TestRedactionReport:
    def test_basic(self):
        report = RedactionReport(
            matches=[RedactionMatch("pem", "PEM", 0, 20)],
            redacted="[REDACTED:pem]",
        )
        assert len(report.matches) == 1
        assert report.redacted == "[REDACTED:pem]"


class TestShannonEntropy:
    def test_basic_entropy(self):
        # High entropy string
        result = shannon_entropy(b"abcdefghijklmnopqrstuvwxyz0123456789!@#$%")
        assert result > 4.0  # should be close to 8.0 for full alphabet

    def test_zero_entropy(self):
        # Single repeated byte
        result = shannon_entropy(b"\x00" * 100)
        assert result == 0.0

    def test_empty_entropy(self):
        result = shannon_entropy(b"")
        assert result == 0.0


class TestFloorCeilCharBoundary:
    def test_floor_boundary(self):
        input_str = "hello world"
        # Position 3 is inside "hello" which is one char boundary
        assert floor_char_boundary(input_str, 3) == 3

    def test_ceil_boundary(self):
        input_str = "hello world"
        # Position 7 is inside "world"
        assert ceil_char_boundary(input_str, 7) == 7


class TestProductionPatterns:
    def test_pattern_count_is_14(self):
        assert len(production_patterns()) == 14

    def test_all_patterns_have_id_and_label(self):
        for pattern in production_patterns():
            assert len(pattern.id) > 0
            assert len(pattern.label) > 0


class TestScanPEMPrivateKey:
    def test_pem_private_key_redaction(self):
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
    # Use chr(0x00A0) for NBSP to avoid Unicode escape issues
    nbsp = chr(0x00A0)
    input_text = "PASSWORD=Sup3rS3cret!\r\nTOKEN=" + nbsp + "=" + nbsp + "Ab3xY9kQ2mN5\r\nnote" + nbsp + "kept\r\n"
    report = SecretScanner().scan(input_text)
    assert len(report.matches) == 2
    for m in report.matches:
        assert m.pattern_id == "env-assignment"
        assert m.match_type == "Hybrid"
    assert report.redacted.startswith("[REDACTED:env-assignment]\r\n")
    # NBSP on non-secret line survives verbatim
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