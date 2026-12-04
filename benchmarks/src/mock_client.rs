//! In-process baseline client: the direct-to-mock path.
//!
//! Plan section 1.1: the baseline latency is
//! `MockOpenAIUpstream::respond()` called **directly inside the harness**
//! — no proxy process, no HTTP hop. Proxy-added overhead is therefore
//! `(client -> proxy -> mock) - (client -> mock)`, which includes the
//! network hop, the serde round trip and all proxy policy work (redaction
//! scan, denylist check, budget accounting, trace recording).
//!
//! The harness reuses `services/proxy-rs`'s own deterministic mock through a
//! path dependency, so the baseline is the exact same code the Rust proxy
//! serves in `CHRONOS_MOCK_UPSTREAM=true` mode — the Python proxy's ported
//! mock is validated separately by the cross-language determinism test.

use std::time::Instant;

use serde_json::{json, Value};
use trace_vault_proxy::mock_upstream::MockOpenAIUpstream;

/// Calls the deterministic mock upstream in-process.
#[derive(Debug, Default)]
pub struct MockClient {
    mock: MockOpenAIUpstream,
}

impl MockClient {
    /// Construct the stateless in-process mock client.
    pub fn new() -> Self {
        Self {
            mock: MockOpenAIUpstream::new(),
        }
    }

    /// The benchmark request payload (plan section 1.2).
    ///
    /// `content_chars` x-characters in one user message (~`chars / 4` prompt
    /// tokens, i.e. ~250 tokens for the default 1000). The model is
    /// configurable so the payload can dodge the per-tenant budget ceiling
    /// the proxies hardcode by default — see
    /// [`crate::general_notes`](crate::general_notes) for the rationale.
    pub fn payload(model: &str, content_chars: usize) -> Value {
        json!({
            "model": model,
            "messages": [{"role": "user", "content": "x".repeat(content_chars)}],
        })
    }

    /// Deterministic mock completion for `request`.
    pub fn respond(&self, request: &Value) -> Value {
        self.mock.respond(request)
    }

    /// Same as [`Self::respond`], plus the wall-clock duration in microseconds.
    pub fn timed_respond(&self, request: &Value) -> (Value, u64) {
        let started = Instant::now();
        let response = self.mock.respond(request);
        (response, started.elapsed().as_micros() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_matches_the_plan_shape() {
        let payload = MockClient::payload("mock", 1000);
        assert_eq!(payload["model"], "mock");
        assert_eq!(payload["messages"][0]["role"], "user");
        assert_eq!(
            payload["messages"][0]["content"]
                .as_str()
                .expect("string")
                .len(),
            1000
        );
        // No OpenAI-required extras: the mock echoes whatever it is given.
        assert!(payload.get("stream").is_none());
    }

    #[test]
    fn baseline_response_is_deterministic() {
        let client = MockClient::new();
        let payload = MockClient::payload("mock", 1000);

        let first = client.respond(&payload);
        for _ in 0..5 {
            assert_eq!(
                client.respond(&payload),
                first,
                "same request, same response"
            );
        }
        // A fresh client must not change the answer: the baseline is stateless.
        assert_eq!(MockClient::new().respond(&payload), first);
        assert_eq!(
            first["choices"][0]["message"]["content"],
            "MOCK-REPLY: ".to_owned() + &"x".repeat(1000)
        );
    }

    #[test]
    fn baseline_usage_math_follows_payload_size() {
        let client = MockClient::new();
        // 1000 chars / 4 = 250 prompt tokens; the echoed content is also
        // 1000 chars, so completion tokens match at 250.
        let response = client.respond(&MockClient::payload("mock", 1000));
        assert_eq!(response["usage"]["prompt_tokens"], 250);
        assert_eq!(response["usage"]["completion_tokens"], 250);
        assert_eq!(response["usage"]["total_tokens"], 500);
    }

    #[test]
    fn timed_baseline_call_reports_a_positive_duration() {
        let client = MockClient::new();
        let payload = MockClient::payload("mock", 1000);
        let (response, micros) = client.timed_respond(&payload);
        assert!(
            micros > 0,
            "a 1KB mock response must take measurable time, got {micros}us"
        );
        assert_eq!(response["usage"]["prompt_tokens"], 250);
    }
}
