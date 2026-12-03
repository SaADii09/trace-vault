//! Secret redaction (Step 2): hybrid regex + Shannon entropy scanner.
//!
//! [`SecretScanner`] runs 14 production patterns covering PEM key/certificate
//! blocks, cloud & SaaS API keys (OpenAI, Anthropic, AWS, GCP, GitHub, Slack,
//! Stripe), JWTs, and `.env`-style secret assignments. Patterns carrying a
//! minimum-entropy threshold are confirmed by a hand-implemented Shannon
//! entropy score computed over the matched slice ± an entropy window, which
//! suppresses low-entropy look-alikes (code strings that merely resemble
//! keys). Resolution is overlap-safe: leftmost-longest wins, and no byte
//! range is ever redacted twice.

use serde::Serialize;

/// Bytes added on each side of a match before entropy scoring.
const DEFAULT_ENTROPY_WINDOW: usize = 32;

/// How a [`RedactionMatch`] was confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    /// Regex matched; the pattern carries no entropy requirement.
    Regex,
    /// Entropy-only confirmation (reserved for future patterns).
    #[allow(dead_code)]
    Entropy,
    /// Regex matched and the Shannon entropy gate passed.
    Hybrid,
}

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
    /// Shannon entropy (bits/byte) over the match ± entropy window, when scored.
    pub entropy: Option<f64>,
    /// How the match was confirmed.
    pub match_type: MatchType,
}

/// Result of scanning a payload: matches plus the redacted text.
#[derive(Debug, Clone, Serialize)]
pub struct RedactionReport {
    /// Applied matches (post overlap resolution), ascending by start.
    pub matches: Vec<RedactionMatch>,
    /// Input with every match replaced by `[REDACTED:<pattern_id>]`.
    pub redacted: String,
}

/// One compiled production pattern.
#[derive(Debug)]
struct SecretPattern {
    id: &'static str,
    label: &'static str,
    regex: regex::Regex,
    /// Minimum Shannon entropy (bits/byte) for the match to count.
    min_entropy: Option<f64>,
    /// Bytes added on each side of the match before entropy scoring.
    entropy_window: usize,
}

impl SecretPattern {
    fn new(
        id: &'static str,
        label: &'static str,
        source: &'static str,
        min_entropy: Option<f64>,
    ) -> Self {
        Self {
            id,
            label,
            regex: compile_pattern(source),
            min_entropy,
            entropy_window: DEFAULT_ENTROPY_WINDOW,
        }
    }
}

/// Compile a pattern with a defensive size limit (ReDoS defense-in-depth).
fn compile_pattern(source: &str) -> regex::Regex {
    regex::RegexBuilder::new(source)
        .size_limit(10_000_000)
        .build()
        .expect("secret pattern must compile")
}

/// Regex + entropy hybrid secret scanner.
#[derive(Debug)]
pub struct SecretScanner {
    patterns: Vec<SecretPattern>,
}

impl SecretScanner {
    /// Build a scanner with the Step 2 production pattern set (14 patterns).
    pub fn new() -> Self {
        Self {
            patterns: production_patterns(),
        }
    }

    /// Number of compiled patterns (surfaced by `PolicyEngine::describe`).
    pub fn pattern_count(&self) -> usize {
        self.patterns.len()
    }

    /// Whether any pattern carries a Shannon entropy gate (surfaced by
    /// `PolicyEngine::describe`).
    pub fn entropy_enabled(&self) -> bool {
        self.patterns.iter().any(|p| p.min_entropy.is_some())
    }

    /// Scan `input` and return the applied matches plus the redacted text.
    pub fn scan(&self, input: &str) -> RedactionReport {
        // 1. Collect candidate matches; entropy-gated patterns must also pass
        //    the Shannon entropy check over the matched slice ± window.
        let mut candidates: Vec<RedactionMatch> = Vec::new();
        for pattern in &self.patterns {
            for hit in pattern.regex.find_iter(input) {
                let (entropy, match_type) = match pattern.min_entropy {
                    None => (None, MatchType::Regex),
                    Some(min) => {
                        let window = entropy_window_slice(
                            input,
                            hit.start(),
                            hit.end(),
                            pattern.entropy_window,
                        );
                        let entropy = shannon_entropy(window.as_bytes());
                        if entropy < min {
                            // Low-entropy look-alike (code, filler): not a secret.
                            continue;
                        }
                        (Some(entropy), MatchType::Hybrid)
                    }
                };
                candidates.push(RedactionMatch {
                    pattern_id: pattern.id,
                    label: pattern.label,
                    start: hit.start(),
                    end: hit.end(),
                    entropy,
                    match_type,
                });
            }
        }

        // 2. Sort by start ascending, then end descending so the longer match
        //    wins when two candidates start at the same offset.
        candidates.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));

        // 3. Overlap-safe single pass: skip any candidate overlapping a match
        //    that already won so the same bytes are never redacted twice.
        let mut applied: Vec<RedactionMatch> = Vec::with_capacity(candidates.len());
        let mut redacted = String::with_capacity(input.len());
        let mut cursor = 0usize;
        for hit in candidates {
            if hit.start < cursor {
                continue;
            }
            redacted.push_str(&input[cursor..hit.start]);
            redacted.push_str("[REDACTED:");
            redacted.push_str(hit.pattern_id);
            redacted.push(']');
            cursor = hit.end;
            applied.push(hit);
        }
        redacted.push_str(&input[cursor..]);

        RedactionReport {
            matches: applied,
            redacted,
        }
    }
}

impl Default for SecretScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Shannon entropy in bits/byte, hand-implemented (no new dependencies).
fn shannon_entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut freq = [0u64; 256];
    for &b in bytes {
        freq[b as usize] += 1;
    }
    let len = bytes.len() as f64;
    freq.iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / len;
            -p * p.log2()
        })
        .sum()
}

/// The matched slice ± `window` bytes, clamped to `input` bounds and to
/// UTF-8 character boundaries so slicing cannot panic.
fn entropy_window_slice(input: &str, start: usize, end: usize, window: usize) -> &str {
    let window_start = floor_char_boundary(input, start.saturating_sub(window));
    let window_end = ceil_char_boundary(input, end.saturating_add(window).min(input.len()));
    &input[window_start..window_end]
}

/// Largest character boundary `<= index`.
fn floor_char_boundary(input: &str, index: usize) -> usize {
    let mut index = index.min(input.len());
    while index > 0 && !input.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Smallest character boundary `>= index`.
fn ceil_char_boundary(input: &str, index: usize) -> usize {
    let mut index = index.min(input.len());
    while index < input.len() && !input.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// Step 2 production pattern catalog (14 patterns).
fn production_patterns() -> Vec<SecretPattern> {
    vec![
        SecretPattern::new(
            "pem-private-key",
            "PEM private key block",
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
            None,
        ),
        SecretPattern::new(
            "pem-certificate",
            "PEM certificate block",
            r"-----BEGIN CERTIFICATE-----[\s\S]*?-----END CERTIFICATE-----",
            None,
        ),
        SecretPattern::new(
            "api-key-openai",
            "OpenAI API key",
            r"sk-[A-Za-z0-9]{16,}",
            Some(3.5),
        ),
        SecretPattern::new(
            "api-key-anthropic",
            "Anthropic API key",
            r"sk-ant-[A-Za-z0-9\-_]{32,}",
            Some(3.5),
        ),
        SecretPattern::new(
            "api-key-generic",
            "Generic sk- or Bearer token",
            r"(?i)(sk-[A-Za-z0-9]{16,}|Bearer\s+[A-Za-z0-9\-_.]{16,})",
            Some(3.0),
        ),
        SecretPattern::new(
            "env-assignment",
            ".env-style secret assignment",
            r"(?im)^[A-Z0-9_]*(TOKEN|SECRET|PASSWORD|API_KEY)[A-Z0-9_]*\s*=\s*\S+",
            Some(2.5),
        ),
        SecretPattern::new(
            "aws-access-key",
            "AWS access key id",
            r"AKIA[0-9A-Z]{16}",
            None,
        ),
        SecretPattern::new(
            "aws-secret-key",
            "AWS secret access key",
            r"[A-Za-z0-9/+=]{40}",
            Some(3.8),
        ),
        SecretPattern::new(
            "gcp-service-account",
            "GCP service account JSON",
            r#""type":\s*"service_account""#,
            None,
        ),
        SecretPattern::new(
            "github-token",
            "GitHub personal access token",
            r"gh[opsu]_[A-Za-z0-9]{36}",
            Some(3.5),
        ),
        SecretPattern::new(
            "slack-token",
            "Slack token",
            r"xox[bpa]-[A-Za-z0-9-]{10,}",
            Some(3.0),
        ),
        SecretPattern::new(
            "stripe-key",
            "Stripe secret key",
            r"sk_(live|test)_[A-Za-z0-9]{24,}",
            Some(3.5),
        ),
        SecretPattern::new(
            "jwt-token",
            "JWT (three dot-separated segments)",
            r"eyJ[A-Za-z0-9-_=]+\.[A-Za-z0-9-_=]+\.[A-Za-z0-9-_=]+",
            None,
        ),
        SecretPattern::new(
            "private-key-raw",
            "Armored private key header (unterminated PEM)",
            r"-----BEGIN (RSA|EC|DSA|OPENSSH|PGP|ENCRYPTED) PRIVATE KEY( BLOCK)?-----",
            None,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pem_private_key_redaction() {
        let input = "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA7f5xK2mPq9RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVvWxYz1a\n-----END RSA PRIVATE KEY-----\n";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 1);
        let m = &report.matches[0];
        assert_eq!(m.pattern_id, "pem-private-key");
        assert_eq!(m.match_type, MatchType::Regex);
        assert_eq!(m.entropy, None);
        assert_eq!(m.start, 0);
        assert_eq!(report.redacted, "[REDACTED:pem-private-key]\n");
    }

    #[test]
    fn test_openai_api_key_entropy() {
        let input = "using key sk-4fG9xK2mPq7RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVvWxYz1a for the call";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 1);
        let m = &report.matches[0];
        assert_eq!(m.pattern_id, "api-key-openai");
        assert_eq!(m.match_type, MatchType::Hybrid);
        assert!(m.entropy.unwrap() >= 3.5);
    }

    #[test]
    fn test_anthropic_api_key() {
        let input = r#"{"api_key": "sk-ant-api03-9xK2mPq7RtVw3yZbC8dE6hJ1kL5nMoP0qRs2TuVv"}"#;
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 1);
        let m = &report.matches[0];
        assert_eq!(m.pattern_id, "api-key-anthropic");
        assert_eq!(m.match_type, MatchType::Hybrid);
        assert!(m.entropy.unwrap() >= 3.5);
        assert_eq!(
            report.redacted,
            r#"{"api_key": "[REDACTED:api-key-anthropic]"}"#
        );
    }

    #[test]
    fn test_env_assignment_redaction() {
        let input = "API_KEY=Ab3xY9kQ2mN5pR8tV\nDB_PASSWORD=Zq7WLr4sTe9yHu2J\nplain line\n";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 2);
        assert!(report.matches[0].start < report.matches[1].start);
        for m in &report.matches {
            assert_eq!(m.pattern_id, "env-assignment");
            assert_eq!(m.match_type, MatchType::Hybrid);
            assert!(m.entropy.unwrap() >= 2.5);
        }
        assert_eq!(
            report.redacted,
            "[REDACTED:env-assignment]\n[REDACTED:env-assignment]\nplain line\n"
        );
    }

    #[test]
    fn test_aws_keys() {
        let input = "aws_access_key_id = AKIAIOSFODNN7EXAMPLE and secret wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 2);
        let access = &report.matches[0];
        assert_eq!(access.pattern_id, "aws-access-key");
        assert_eq!(access.match_type, MatchType::Regex);
        assert_eq!(access.entropy, None);
        let secret = &report.matches[1];
        assert_eq!(secret.pattern_id, "aws-secret-key");
        assert_eq!(secret.match_type, MatchType::Hybrid);
        assert!(secret.entropy.unwrap() >= 3.8);
    }

    #[test]
    fn test_github_pat() {
        let input = "token: ghp_Rs2TuVvWxYz1a3B5c7D9eF1g3i5j7k9lM4nQ";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 1);
        let m = &report.matches[0];
        assert_eq!(m.pattern_id, "github-token");
        assert_eq!(m.match_type, MatchType::Hybrid);
        assert!(m.entropy.unwrap() >= 3.5);
    }

    #[test]
    fn test_jwt_token_structural() {
        let input = "token eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c end";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 1);
        let m = &report.matches[0];
        assert_eq!(m.pattern_id, "jwt-token");
        assert_eq!(m.match_type, MatchType::Regex);
        assert_eq!(m.entropy, None);
    }

    #[test]
    fn test_overlap_resolution_longer_wins() {
        // Same start offset: the full PEM block (longer) beats the
        // header-only private-key-raw match.
        let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----\n";
        let report = SecretScanner::new().scan(pem);
        assert_eq!(report.matches.len(), 1);
        assert_eq!(report.matches[0].pattern_id, "pem-private-key");
        assert_eq!(report.redacted, "[REDACTED:pem-private-key]\n");

        // Leftmost-longest: the generic `Bearer ...` match (starts earlier,
        // covers the key) wins over the shorter bare-key match inside it.
        let bearer = "Bearer sk-Ab3xY9kQ2mN5pR8tVwXyZ1234567890abcd";
        let report = SecretScanner::new().scan(bearer);
        assert_eq!(report.matches.len(), 1);
        assert_eq!(report.matches[0].pattern_id, "api-key-generic");
        assert_eq!(report.redacted, "[REDACTED:api-key-generic]");
    }

    #[test]
    fn test_crlf_and_unicode() {
        let input =
            "PASSWORD=Sup3rS3cret!\r\nTOKEN\u{00A0}=\u{00A0}Ab3xY9kQ2mN5\r\nnote\u{00A0}kept\r\n";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 2);
        for m in &report.matches {
            assert_eq!(m.pattern_id, "env-assignment");
            assert_eq!(m.match_type, MatchType::Hybrid);
        }
        assert!(report.redacted.starts_with("[REDACTED:env-assignment]\r\n"));
        // The NBSP on the non-secret line survives verbatim.
        assert!(report.redacted.ends_with("note\u{00A0}kept\r\n"));
    }

    #[test]
    fn test_entropy_false_positive_code() {
        let scanner = SecretScanner::new();
        let code = "let k = \"sk-aaaaaaaaaaaaaaaaaaaa\";";
        let report = scanner.scan(code);
        assert!(
            report.matches.is_empty(),
            "low-entropy look-alike must not match"
        );
        assert_eq!(report.redacted, code);
    }

    #[test]
    fn test_redaction_report_order() {
        let input = "API_TOKEN=Ab3xY9kQ2mN5pR8tV Bearer Zx9K2mPq7RtVw3yZbC8 done";
        let report = SecretScanner::new().scan(input);
        assert_eq!(report.matches.len(), 2);
        assert!(report.matches[0].start < report.matches[1].start);
        assert_eq!(report.matches[0].pattern_id, "env-assignment");
        assert_eq!(report.matches[1].pattern_id, "api-key-generic");
        assert_eq!(
            report.redacted,
            "[REDACTED:env-assignment] [REDACTED:api-key-generic] done"
        );
    }

    #[test]
    fn test_empty_and_no_match() {
        let scanner = SecretScanner::new();
        assert_eq!(scanner.pattern_count(), 14);
        let empty = scanner.scan("");
        assert!(empty.matches.is_empty());
        assert_eq!(empty.redacted, "");
        let none = scanner.scan("hello world, nothing secret here");
        assert!(none.matches.is_empty());
        assert_eq!(none.redacted, "hello world, nothing secret here");
    }
}
