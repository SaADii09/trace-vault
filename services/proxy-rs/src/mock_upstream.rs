//! Deterministic mock OpenAI upstream (Step 1 scaffold; Step 3 completion).
//!
//! Active while `CHRONOS_MOCK_UPSTREAM=true` (the default). Identical
//! requests always yield byte-identical responses — no network, no cost —
//! so local tests and benchmarks are reproducible (SPEC.md).
//!
//! Determinism inputs: the full request body, the optional OpenAI `seed`
//! parameter, the model name, and the prompt text. The OpenAI `seed` moves
//! the response id and the `system_fingerprint` without changing the echoed
//! content or the usage numbers, mirroring the real upstream contract.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde_json::{json, Value};

/// Deterministic fake OpenAI chat-completions upstream.
#[derive(Debug, Default)]
pub struct MockOpenAIUpstream;

impl MockOpenAIUpstream {
    /// Construct the mock (stateless).
    pub fn new() -> Self {
        Self
    }

    /// Build the deterministic chat completion for `request`.
    ///
    /// The assistant reply echoes the last user message so callers can
    /// assert on it; usage numbers derive from payload sizes so the same
    /// input always produces the same totals. `created` is pinned to the
    /// epoch to keep the whole response deterministic.
    pub fn respond(&self, request: &Value) -> Value {
        let model = Self::model_of(request);

        let messages = request
            .get("messages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let last_user = messages
            .iter()
            .rev()
            .find(|message| message.get("role").and_then(Value::as_str) == Some("user"))
            .and_then(|message| message.get("content").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();

        let prompt_tokens = Self::prompt_tokens_of(&messages);
        let completion_tokens = Self::completion_tokens_of(last_user.len());

        self.respond_with_usage(
            &model,
            &last_user,
            request,
            prompt_tokens,
            completion_tokens,
        )
    }

    /// Respond with caller-supplied usage totals.
    ///
    /// Exposed for tests and for the Step 3 budget reconciliation: the
    /// proxy knows the real token counts from the upstream response and must
    /// be able to assert on exactly what the budget tracker saw, without
    /// re-deriving them from the payload.
    pub fn respond_with_usage(
        &self,
        model: &str,
        last_user: &str,
        request: &Value,
        prompt_tokens: u64,
        completion_tokens: u64,
    ) -> Value {
        json!({
            "id": Self::completion_id_for(request),
            "object": "chat.completion",
            "created": 0,
            "model": model,
            "system_fingerprint": Self::system_fingerprint(model, last_user),
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": format!("MOCK-REPLY: {last_user}"),
                },
                "finish_reason": "stop",
            }],
            "usage": {
                "prompt_tokens": prompt_tokens,
                "completion_tokens": completion_tokens,
                "total_tokens": prompt_tokens + completion_tokens,
            },
        })
    }

    /// Stable completion id: a hash of the whole request plus its `seed`.
    ///
    /// Exposed publicly so tests can assert on the identity of a response
    /// without rebuilding the whole envelope.
    pub fn completion_id(&self, request: &Value) -> String {
        Self::completion_id_for(request)
    }

    /// Hash the request together with its `seed` for the completion id.
    fn completion_id_for(request: &Value) -> String {
        let seed = request
            .get("seed")
            .and_then(Value::as_i64)
            .unwrap_or_default();
        // Seed into the same hash so two otherwise identical requests with
        // different seeds answer with different ids, as OpenAI does.
        format!("chatcmpl-mock-{:016x}", stable_seeded_hash(request, seed))
    }

    /// Deterministic `system_fingerprint`: a hash of model + prompt text,
    /// matching the real upstream's "which model build answered this" shape.
    pub fn system_fingerprint(model: &str, prompt: &str) -> String {
        format!("fp_{:016x}", Self::fingerprint_hash(model, prompt))
    }

    /// Model named in the request, or the deterministic mock default.
    fn model_of(request: &Value) -> String {
        request
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("trace-vault-mock")
            .to_string()
    }

    /// Prompt tokens derived from message payload sizes (4 chars ≈ 1 token,
    /// minimum 1 so a zero-length prompt still prices a request).
    fn prompt_tokens_of(messages: &[Value]) -> u64 {
        let chars: usize = messages
            .iter()
            .map(|message| {
                message
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .len()
            })
            .sum();
        (chars / 4).max(1) as u64
    }

    /// Completion tokens for a payload of `chars` (4 chars ≈ 1 token, min 1).
    fn completion_tokens_of(chars: usize) -> u64 {
        (chars / 4).max(1) as u64
    }

    /// Hash of model + prompt text for the system fingerprint.
    fn fingerprint_hash(model: &str, prompt: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        model.hash(&mut hasher);
        prompt.hash(&mut hasher);
        hasher.finish()
    }
}

/// Stable, seed-fixed hash so identical requests share an id across runs.
fn stable_seeded_hash(value: &Value, seed: i64) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.to_string().hash(&mut hasher);
    seed.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(content: &str) -> Value {
        json!({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": content}],
        })
    }

    #[test]
    fn test_mock_deterministic_id() {
        let mock = MockOpenAIUpstream::new();
        let body = request("hello deterministic world");

        // The same request must always produce the same id, across repeated
        // calls and across fresh mock instances.
        let first = mock.completion_id(&body);
        for _ in 0..10 {
            assert_eq!(mock.completion_id(&body), first, "id must be stable");
            assert_eq!(MockOpenAIUpstream::new().completion_id(&body), first);
        }
        assert!(
            first.starts_with("chatcmpl-mock-"),
            "id keeps the OpenAI-ish prefix: {first}"
        );
    }

    #[test]
    fn test_mock_seed_variation() {
        let mock = MockOpenAIUpstream::new();
        let body = request("same prompt, different seeds");

        let unseeded = mock.respond(&body);
        let seed_zero = mock.respond(&json!({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
            "seed": 0,
        }));
        let seed_one = mock.respond(&json!({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
            "seed": 1,
        }));

        assert_ne!(
            unseeded["id"], seed_zero["id"],
            "the explicit seed must move the id"
        );
        assert_ne!(
            seed_zero["id"], seed_one["id"],
            "different seeds must produce different ids"
        );

        // A seed changes the identity, never the echoed content or usage.
        for other in [&seed_zero, &seed_one] {
            assert_eq!(
                unseeded["system_fingerprint"], other["system_fingerprint"],
                "the fingerprint tracks model+prompt only"
            );
            assert_eq!(unseeded["usage"], other["usage"]);
            assert_eq!(
                unseeded["choices"][0]["message"]["content"],
                other["choices"][0]["message"]["content"]
            );
        }

        // Same seed, same id.
        let seed_one_again = mock.respond(&json!({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "same prompt, different seeds"}],
            "seed": 1,
        }));
        assert_eq!(seed_one["id"], seed_one_again["id"]);
    }

    #[test]
    fn test_mock_system_fingerprint() {
        let mock = MockOpenAIUpstream::new();

        let a = mock.respond(&request("prompt one"));
        let b = mock.respond(&request("prompt one"));
        let c = mock.respond(&request("prompt two"));
        let other_model = mock.respond(&json!({
            "model": "gpt-4o-mini",
            "messages": [{"role": "user", "content": "prompt one"}],
        }));

        assert_eq!(
            a["system_fingerprint"], b["system_fingerprint"],
            "the same model+prompt must fingerprint identically"
        );
        assert_ne!(
            a["system_fingerprint"], c["system_fingerprint"],
            "a different prompt must fingerprint differently"
        );
        assert_ne!(
            a["system_fingerprint"], other_model["system_fingerprint"],
            "a different model must fingerprint differently"
        );
        for fingerprint in [
            &a["system_fingerprint"],
            &c["system_fingerprint"],
            &other_model["system_fingerprint"],
        ] {
            let text = fingerprint.as_str().expect("fingerprint is a string");
            assert!(text.starts_with("fp_"), "fingerprint prefix: {text}");
            assert_eq!(text.len(), 3 + 16, "fp_ + 16 hex digits: {text}");
        }

        // The deterministic helpers agree with the wire values.
        assert_eq!(
            MockOpenAIUpstream::system_fingerprint("gpt-4o", "prompt one"),
            a["system_fingerprint"].as_str().unwrap()
        );
        let seeded = mock.respond(&json!({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "prompt one"}],
            "seed": 99,
        }));
        assert_eq!(
            seeded["system_fingerprint"], a["system_fingerprint"],
            "a seed changes the id, never the fingerprint"
        );
    }

    #[test]
    fn test_mock_usage_follows_payload_size() {
        let mock = MockOpenAIUpstream::new();
        let body = request(&"x".repeat(4000));
        let response = mock.respond(&body);
        assert_eq!(response["usage"]["prompt_tokens"], 1000);
        assert_eq!(response["usage"]["completion_tokens"], 1000);
        assert_eq!(response["usage"]["total_tokens"], 2000);

        let with_usage = mock.respond_with_usage("gpt-4o", "x", &body, 7, 11);
        assert_eq!(with_usage["usage"]["prompt_tokens"], 7);
        assert_eq!(with_usage["usage"]["completion_tokens"], 11);
        assert_eq!(with_usage["usage"]["total_tokens"], 18);
    }

    #[test]
    fn test_mock_echoes_last_user_message() {
        let mock = MockOpenAIUpstream::new();
        let response = mock.respond(&json!({
            "model": "gpt-4o",
            "messages": [
                {"role": "system", "content": "you are helpful"},
                {"role": "user", "content": "first"},
                {"role": "assistant", "content": "sure"},
                {"role": "user", "content": "second and last"},
            ],
        }));
        assert_eq!(
            response["choices"][0]["message"]["content"],
            "MOCK-REPLY: second and last"
        );
        assert_eq!(response["created"], 0);
        // A request with no user messages still answers, echoing nothing.
        let no_user = mock.respond(&json!({"model": "gpt-4o", "messages": []}));
        assert_eq!(no_user["choices"][0]["message"]["content"], "MOCK-REPLY: ");
        assert_eq!(no_user["usage"]["prompt_tokens"], 1);
    }
}
