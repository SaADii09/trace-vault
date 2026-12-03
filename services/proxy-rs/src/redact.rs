//! Secret redaction scaffolding (Step 1).
//!
//! [`SecretScanner`] runs placeholder regex patterns for common secret
//! shapes (API keys, PEM blocks, `.env` assignments). Pattern tuning and
//! entropy scoring land in Step 2 per STEPS.md.

use serde::Serialize;

/// A single secret match found by [`SecretScanner::scan`].
#[derive(Debug, Clone, Serialize)]
pub struct RedactionMatch {
    /// Stable identifier of the pattern that matched, e.g. `"pem-private-key"`.
    pub pattern_id: &'static str,
    /// Human-readable label, e.g. `"PEM private key block"`.
    pub label: &'static str,
    /// 0-based byte offset of the match start.
    pub start: usize,
    /// 0-based byte offset just past the match end.
    pub end: usize,
}

/// Result of scanning a payload: matches plus the redacted text.
#[derive(Debug, Clone, Serialize)]
pub struct RedactionReport {
    /// Matches in ascending start order.
    pub matches: Vec<RedactionMatch>,
    /// Input with every match replaced by `[REDACTED:<pattern_id>]`.
    pub redacted: String,
}

/// One compiled placeholder pattern.
#[derive(Debug)]
struct SecretPattern {
    id: &'static str,
    label: &'static str,
    regex: regex::Regex,
}

/// Regex-based secret scanner with placeholder patterns until the Step 2
/// regex/entropy tuning.
#[derive(Debug)]
pub struct SecretScanner {
    patterns: Vec<SecretPattern>,
}

impl SecretScanner {
    /// Build a scanner with the Step 1 placeholder pattern set.
    pub fn new() -> Self {
        Self {
            patterns: placeholder_patterns(),
        }
    }

    /// Number of compiled patterns (surfaced by `PolicyEngine::describe`).
    pub fn pattern_count(&self) -> usize {
        self.patterns.len()
    }

    /// Scan `input` and return matches plus the redacted text.
    pub fn scan(&self, input: &str) -> RedactionReport {
        let mut matches = Vec::new();
        for pattern in &self.patterns {
            for hit in pattern.regex.find_iter(input) {
                matches.push(RedactionMatch {
                    pattern_id: pattern.id,
                    label: pattern.label,
                    start: hit.start(),
                    end: hit.end(),
                });
            }
        }
        matches.sort_by_key(|hit| hit.start);

        let mut redacted = String::with_capacity(input.len());
        let mut cursor = 0usize;
        for hit in &matches {
            if hit.start < cursor {
                // Overlaps an earlier match that already won; skip so the
                // same bytes are never redacted twice.
                continue;
            }
            redacted.push_str(&input[cursor..hit.start]);
            redacted.push_str("[REDACTED:");
            redacted.push_str(hit.pattern_id);
            redacted.push(']');
            cursor = hit.end;
        }
        redacted.push_str(&input[cursor..]);

        RedactionReport { matches, redacted }
    }
}

impl Default for SecretScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Placeholder patterns until the Step 2 regex/entropy tuning.
fn placeholder_patterns() -> Vec<SecretPattern> {
    vec![
        SecretPattern {
            id: "pem-private-key",
            label: "PEM private key block",
            regex: regex::Regex::new(
                r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
            )
            .expect("pem pattern must compile"),
        },
        SecretPattern {
            id: "api-key-bearer",
            label: "OpenAI-style key or Bearer token",
            regex: regex::Regex::new(r"(?i)(sk-[A-Za-z0-9]{16,}|Bearer\s+[A-Za-z0-9\-_.]{16,})")
                .expect("api key pattern must compile"),
        },
        SecretPattern {
            id: "env-assignment",
            label: ".env-style secret assignment",
            regex: regex::Regex::new(
                r"(?im)^[A-Z0-9_]*(TOKEN|SECRET|PASSWORD|API_KEY)[A-Z0-9_]*\s*=\s*\S+",
            )
            .expect("env pattern must compile"),
        },
    ]
}
