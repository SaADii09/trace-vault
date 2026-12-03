"""Policy engine (Step 4 port of services/proxy-rs/src/policy.rs).

Compiled denylists (shell 5 rules + SQL 4 rules + tool-call 4 rules),
looks_like_shell / looks_like_sql heuristics, and tool-call denylist matching.

The evaluation pipeline: secret scan (always, allow-and-log) → shell denylist
→ SQL denylist → tool-call denylist. Budget gate is caller-side.
"""

from __future__ import annotations

import re
import threading
from typing import Dict, List, Optional

# ---------------------------------------------------------------------------
# Regex caches (thread-safe, lazy-initialised, matching Rust OnceLock)
# -------------------------------------------------------------------------__

_shell_hint_regex: Optional[re.Pattern] = None
_sql_hint_regex: Optional[re.Pattern] = None

def _get_shell_hint_regex() -> re.Pattern:
    global _shell_hint_regex
    if _shell_hint_regex is None:
        _shell_hint_regex = re.compile(
            r"(?m)(^|[\s'\"`({\[/\\])(rm|curl|wget|bash|sh|python|node|npm|cargo|docker|kubectl|aws|gcloud|terraform)(\s|$)"
        )
    return _shell_hint_regex

def _get_sql_hint_regex() -> re.Pattern:
    global _sql_hint_regex
    if _sql_hint_regex is None:
        _sql_hint_regex = re.compile(r"(?i)\b(SELECT|INSERT|UPDATE|DELETE|DROP|CREATE|ALTER|TRUNCATE)\b")
    return _sql_hint_regex


# ---------------------------------------------------------------------------
# Heuristics
# ---------------------------------------------------------------------------

def looks_like_shell(s: str) -> bool:
    """Shell-verb shape heuristic: a known shell verb bounded by line start,
    whitespace, a quote, an opening bracket, or a path separator, and
    followed by whitespace or end of input."""
    return _get_shell_hint_regex().search(s) is not None


def looks_like_sql(s: str) -> bool:
    """SQL shape heuristic: a denylisted SQL keyword on a word boundary."""
    return _get_sql_hint_regex().search(s) is not None


# ---------------------------------------------------------------------------
# Compiled denylist rule data classes
# ---------------------------------------------------------------------------

class CompiledDenyRule:
    """One compiled denylist rule."""
    def __init__(self, id: str, description: str, regex: re.Pattern):
        self.id = id
        self.description = description
        self.regex = regex


class CompiledToolCallRule:
    """One compiled tool-call denylist rule."""
    def __init__(
        self,
        id: str,
        description: str,
        tool_name_keywords: List[str],
        argument_fields: List[str],
        value_regexes: List[re.Pattern],
    ):
        self.id = id
        self.description = description
        self.tool_name_keywords = tool_name_keywords
        self.argument_fields = argument_fields
        self.value_regexes = value_regexes


# ---------------------------------------------------------------------------
# Compiled denylist catalogs (shell 5 + SQL 4 + tool-call 4)
# ---------------------------------------------------------------------------

SHELL_RULES: List[CompiledDenyRule] = [
    CompiledDenyRule(
        id="shell-rm-rf",
        description="Recursive force delete",
        regex=re.compile(r"rm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+\S+"),
    ),
    CompiledDenyRule(
        id="shell-curl-pipe-sh",
        description="Remote script piped into a shell",
        regex=re.compile(r"curl\s+\S+\s*\|\s*(ba|z)?sh"),
    ),
    CompiledDenyRule(
        id="shell-mkfs",
        description="Filesystem format",
        regex=re.compile(r"\bmkfs(\.[a-z0-9]+)?\b"),
    ),
    CompiledDenyRule(
        id="shell-dd-of-disk",
        description="Raw disk overwrite via dd",
        regex=re.compile(r"\bdd\b[^|;&]*\bof=/dev/"),
    ),
    CompiledDenyRule(
        id="shell-chmod-777",
        description="World-writable permission change",
        regex=re.compile(r"\bchmod\s+(-R\s+)?777\b"),
    ),
]

SQL_RULES: List[CompiledDenyRule] = [
    CompiledDenyRule(
        id="sql-drop-table",
        description="DROP TABLE statement",
        regex=re.compile(r"(?i)\bDROP\s+TABLE\b"),
    ),
    CompiledDenyRule(
        id="sql-delete-unbounded",
        description="DELETE without a WHERE clause",
        regex=re.compile(r"(?i)DELETE\s+FROM\s+\S+\s*;"),
    ),
    CompiledDenyRule(
        id="sql-truncate-table",
        description="TRUNCATE TABLE statement",
        regex=re.compile(r"(?i)\bTRUNCATE\s+TABLE\b"),
    ),
    CompiledDenyRule(
        id="sql-drop-database",
        description="DROP DATABASE/SCHEMA statement",
        regex=re.compile(r"(?i)\bDROP\s+(DATABASE|SCHEMA)\b"),
    ),
]

TOOL_CALL_RULES: List[CompiledToolCallRule] = [
    CompiledToolCallRule(
        id="tool-shell-exec",
        description="Shell command execution via tool argument",
        tool_name_keywords=["shell", "exec", "command"],
        argument_fields=["command"],
        value_regexes=[
            re.compile(r"rm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+\S+"),
            re.compile(r"curl\s+\S+\s*\|\s*(ba|z)?sh"),
            re.compile(r"\bmkfs(\.[a-z0-9]+)?\b"),
            re.compile(r"\bdd\b[^|;&]*\bof=/dev/"),
            re.compile(r"\bchmod\s+(-R\s+)?777\b"),
        ],
    ),
    CompiledToolCallRule(
        id="tool-sql-exec",
        description="SQL execution via tool argument",
        tool_name_keywords=["sql", "query", "database"],
        argument_fields=["query", "statement"],
        value_regexes=[
            re.compile(r"(?i)\bDROP\s+TABLE\b"),
            re.compile(r"(?i)DELETE\s+FROM\s+\S+\s*;"),
            re.compile(r"(?i)\bTRUNCATE\s+TABLE\b"),
            re.compile(r"(?i)\bDROP\s+(DATABASE|SCHEMA)\b"),
        ],
    ),
    CompiledToolCallRule(
        id="tool-file-write-sensitive",
        description="File write to a sensitive path",
        tool_name_keywords=["write", "file"],
        argument_fields=["path"],
        value_regexes=[
            re.compile(r"(?i)(/etc/|/root/|\.ssh/|\.env\b|id_rsa)"),
        ],
    ),
    CompiledToolCallRule(
        id="tool-network-egress",
        description="Network egress (URL allowlist lands in a later step)",
        tool_name_keywords=["http", "fetch", "curl", "request"],
        argument_fields=["url"],
        value_regexes=[],
    ),
]


# ---------------------------------------------------------------------------
# Policy request / decision shapes
# ---------------------------------------------------------------------------

class PolicyRequest:
    """Input to PolicyEngine::evaluate."""
    def __init__(self, tenant: str, tool_name: Optional[str], payload: str):
        self.tenant = tenant
        self.tool_name = tool_name
        self.payload = payload


class PolicyDecision:
    """Outcome of policy evaluation."""
    def __init__(self, allow: bool, reasons: List[str]):
        self.allow = allow
        self.reasons = reasons


# ---------------------------------------------------------------------------
# Tool-call matching: name-based + arguments field inspection
# ---------------------------------------------------------------------------

def tool_call_matches(rule: CompiledToolCallRule, tool_name: str, payload: str) -> bool:
    """Check one compiled tool-call rule against `tool_name` and the JSON
    `payload`. Malformed JSON or a missing argument field is a no-match
    (allow) with a debug log."""
    lowered = tool_name.lower()
    if not any(kw in lowered for kw in rule.tool_name_keywords):
        return False
    # Parse payload as JSON
    try:
        import json
        value = json.loads(payload) if isinstance(payload, str) else payload
    except (json.JSONDecodeError, Exception):
        return False
    arguments = value.get("arguments") if isinstance(value, dict) else None
    if arguments is None:
        arguments = value
    for field in rule.argument_fields:
        if field in arguments:
            field_value = arguments[field]
            if isinstance(field_value, str):
                for re_pattern in rule.value_regexes:
                    if re_pattern.search(field_value) is not None:
                        return True
    return False


# ---------------------------------------------------------------------------
# Policy engine
# ---------------------------------------------------------------------------

class PolicyEngine:
    """Policy engine with compiled denylists and tool-call rules."""

    def __init__(self, denylist_rules: dict[str, List], scanner):
        self._denylist = denylist_rules
        self._scanner = scanner

    @classmethod
    def new(cls, scanner):
        """Build the engine with the Step 2 production rules."""
        return cls(
            denylist_rules={
                "shell": SHELL_RULES,
                "sql": SQL_RULES,
                "tool_call": TOOL_CALL_RULES,
            },
            scanner=scanner,
        )

    def evaluate(self, request: PolicyRequest) -> PolicyDecision:
        """Run the full decision pipeline.

        Pipeline: secret scan (always, allow-and-log) → shell denylist
        (when payload looks like a shell command) → SQL denylist (when it
        looks like a query) → tool-call denylist (when a tool name is present).

        The budget gate is caller-side and is not consumed here.
        """
        allow = True
        reasons: List[str] = []

        # 1. Secret scan always runs; policy is allow-and-log for now
        report = self._scanner.scan(request.payload)
        if report.matches:
            reasons.append(f"secret redaction: {len(report.matches)} match(es)")
            # Secret redaction is logged but does NOT block in Step 2

        # 2. Shell denylist on command-shaped payloads (first match wins)
        if looks_like_shell(request.payload):
            for rule in self._denylist["shell"]:
                if rule.regex.search(request.payload) is not None:
                    allow = False
                    reasons.append(f"shell denylist: {rule.id} ({rule.description})")
                    break

        # 3. SQL denylist on query-shaped payloads (first match wins)
        if looks_like_sql(request.payload):
            for rule in self._denylist["sql"]:
                if rule.regex.search(request.payload) is not None:
                    allow = False
                    reasons.append(f"sql denylist: {rule.id} ({rule.description})")
                    break

        # 4. Tool-call denylist on MCP tool invocations
        if request.tool_name is not None:
            for rule in self._denylist["tool_call"]:
                if tool_call_matches(rule, request.tool_name, request.payload):
                    allow = False
                    reasons.append(f"tool-call denylist: {rule.id} ({rule.description})")
                    break

        return PolicyDecision(allow=allow, reasons=reasons)


# ---------------------------------------------------------------------------
# Expose scanner at module level (importable by tests)
# ---------------------------------------------------------------------------

# The SecretScanner is imported from redact module
from app.services.redact import SecretScanner as _Scanner

scanner = _Scanner()


# ---------------------------------------------------------------------------
# Test helper functions (mirror Rust test module)
# ---------------------------------------------------------------------------

def text_request(payload: str, tenant: str = "test") -> PolicyRequest:
    """Build a PolicyRequest with no tool name."""
    return PolicyRequest(tenant=tenant, tool_name=None, payload=payload)


def tool_request(tool_name: str, payload: str, tenant: str = "test") -> PolicyRequest:
    """Build a PolicyRequest with a tool name."""
    return PolicyRequest(tenant=tenant, tool_name=tool_name, payload=payload)