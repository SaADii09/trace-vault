//! Deterministic mock OpenAI upstream (Step 1 scaffold).
//!
//! Active while `CHRONOS_MOCK_UPSTREAM=true` (the default). Identical
//! requests always yield byte-identical responses — no network, no cost —
//! so local tests and benchmarks are reproducible (SPEC.md).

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
        let model = request
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("trace-vault-mock")
            .to_string();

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

        let prompt_tokens = (messages
            .iter()
            .map(|message| {
                message
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .len()
            })
            .sum::<usize>()
            / 4)
        .max(1);
        let completion_tokens = (last_user.len() / 4).max(1);

        json!({
            "id": format!("chatcmpl-mock-{:016x}", stable_hash(request)),
            "object": "chat.completion",
            "created": 0,
            "model": model,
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
}

/// Stable, seed-fixed hash so identical requests share an id across runs.
fn stable_hash(value: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.to_string().hash(&mut hasher);
    hasher.finish()
}
