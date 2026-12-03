//! Live OpenAI-compatible upstream forwarding (Step 3).
//!
//! Active only when `CHRONOS_MOCK_UPSTREAM=false`. The proxy POSTs the
//! (already redacted-for-accounting) chat request to
//! `{OPENAI_BASE_URL}/v1/chat/completions` with bearer auth and hands the
//! raw upstream JSON back to the handler, which then reconciles the budget
//! from the reported usage (plan §3.2).
//!
//! Error mapping (plan §6): transport failures become `502`, an upstream
//! `401` stays `401`, an upstream `429` stays `429`, and any other upstream
//! status becomes `502` carrying the upstream body for debugging.

use serde_json::Value;

/// Environment variable holding the OpenAI API key.
pub const OPENAI_API_KEY_ENV: &str = "OPENAI_API_KEY";

/// Environment variable overriding the upstream base URL.
pub const OPENAI_BASE_URL_ENV: &str = "OPENAI_BASE_URL";

/// Default upstream base URL.
pub const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com";

/// Failure modes of a live upstream call, mapped to HTTP statuses by the
/// handler (plan §6, "Error mapping").
#[derive(Debug)]
pub enum LiveUpstreamError {
    /// The request could not be transported at all (DNS, TLS, timeout).
    Transport(String),
    /// The upstream answered with a non-success HTTP status.
    Status {
        /// HTTP status returned by the upstream.
        status: reqwest::StatusCode,
        /// Response body, for diagnostics.
        body: Value,
    },
}

impl std::fmt::Display for LiveUpstreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(message) => write!(f, "upstream unreachable: {message}"),
            Self::Status { status, body } => {
                write!(f, "upstream returned HTTP {status}: {body}")
            }
        }
    }
}

impl std::error::Error for LiveUpstreamError {}

/// HTTP status the proxy should answer with for a live-upstream failure.
impl LiveUpstreamError {
    /// Map the failure onto a proxy status code (plan §6).
    pub fn status_code(&self) -> axum::http::StatusCode {
        match self {
            Self::Transport(_) => axum::http::StatusCode::BAD_GATEWAY,
            Self::Status { status, .. } => match status.as_u16() {
                // Preserve the two statuses that carry real meaning for the
                // caller; everything else degrades to a gateway error.
                401 => axum::http::StatusCode::UNAUTHORIZED,
                429 => axum::http::StatusCode::TOO_MANY_REQUESTS,
                _ => axum::http::StatusCode::BAD_GATEWAY,
            },
        }
    }
}

/// Live OpenAI-compatible chat-completions upstream.
#[derive(Debug, Clone)]
pub struct LiveOpenAIUpstream {
    client: reqwest::Client,
    base_url: String,
}

impl LiveOpenAIUpstream {
    /// Build a client against `base_url`.
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    /// Build a client from the environment, or `None` when no API key is
    /// configured (the honest `501` path — never a panic, plan §6).
    pub fn from_env() -> Option<Self> {
        let api_key = std::env::var(OPENAI_API_KEY_ENV).ok()?;
        if api_key.is_empty() {
            return None;
        }
        let base_url = std::env::var(OPENAI_BASE_URL_ENV)
            .ok()
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| DEFAULT_OPENAI_BASE_URL.to_string());
        Some(Self::new(base_url))
    }

    /// Configured base URL (no credentials in it).
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Whether the environment can support live forwarding.
    pub fn available_from_env() -> bool {
        Self::from_env().is_some()
    }

    /// POST a chat completion upstream and return the raw JSON.
    ///
    /// # Errors
    /// [`LiveUpstreamError::Transport`] when the call cannot be made;
    /// [`LiveUpstreamError::Status`] when the upstream answers non-2xx.
    pub async fn chat_completions(&self, request: &Value) -> Result<Value, LiveUpstreamError> {
        let response = self
            .client
            .post(format!("{}/v1/chat/completions", self.base_url))
            .bearer_auth(
                std::env::var(OPENAI_API_KEY_ENV)
                    .map_err(|error| LiveUpstreamError::Transport(error.to_string()))?,
            )
            .json(request)
            .send()
            .await
            .map_err(|error| LiveUpstreamError::Transport(error.to_string()))?;

        let status = response.status();
        let body = response
            .json::<Value>()
            .await
            .unwrap_or_else(|error| serde_json::json!({"error": {"message": error.to_string()}}));

        if status.is_success() {
            Ok(body)
        } else {
            Err(LiveUpstreamError::Status { status, body })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_env_without_api_key() {
        // Tests never set OPENAI_API_KEY, so the live path must report
        // unavailable rather than panic or invent credentials.
        assert!(
            !LiveOpenAIUpstream::available_from_env(),
            "live upstream must be unavailable without a key"
        );
        assert!(LiveOpenAIUpstream::from_env().is_none());
    }

    #[test]
    fn test_new_normalizes_base_url() {
        assert_eq!(
            LiveOpenAIUpstream::new("https://api.example.com/").base_url(),
            "https://api.example.com",
            "a trailing slash is trimmed so `/v1/...` never doubles up"
        );
        assert_eq!(
            LiveOpenAIUpstream::new("https://api.example.com").base_url(),
            "https://api.example.com"
        );
    }

    #[test]
    fn test_error_status_mapping() {
        let transport = LiveUpstreamError::Transport("dns".to_string());
        assert_eq!(transport.status_code(), axum::http::StatusCode::BAD_GATEWAY);

        let unauthorized = LiveUpstreamError::Status {
            status: reqwest::StatusCode::UNAUTHORIZED,
            body: serde_json::json!({"error": {"message": "bad key"}}),
        };
        assert_eq!(
            unauthorized.status_code(),
            axum::http::StatusCode::UNAUTHORIZED,
            "upstream 401 stays 401"
        );

        let limited = LiveUpstreamError::Status {
            status: reqwest::StatusCode::TOO_MANY_REQUESTS,
            body: serde_json::json!({"error": {"message": "slow down"}}),
        };
        assert_eq!(
            limited.status_code(),
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            "upstream 429 stays 429"
        );

        let bad_gateway = LiveUpstreamError::Status {
            status: reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            body: serde_json::json!({"error": {"message": "boom"}}),
        };
        assert_eq!(
            bad_gateway.status_code(),
            axum::http::StatusCode::BAD_GATEWAY,
            "other upstream statuses degrade to 502"
        );
        assert!(bad_gateway.to_string().contains("500"));
    }
}
