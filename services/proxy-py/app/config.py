"""Service configuration via pydantic-settings.

Every value is read from an environment variable (see the field comments for
the exact variable names — they mirror ``services/proxy-rs/src/main.rs`` and
``lib.rs``) and falls back to a safe default so the service boots with zero
configuration, exactly like the Rust proxy does.
"""

from pydantic import AliasChoices, Field
from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    """Proxy settings (mirrors the Rust CLI + ``.env.example`` keys).

    - ``PROXY_PORT`` — TCP port bound on ``0.0.0.0`` (Rust default: 8080).
    - ``CHRONOS_MOCK_UPSTREAM`` — serve deterministic mock responses instead
      of forwarding upstream (Rust default: ``true``). Note the unprefixed
      variable name: it is the *upstream* flag shared by both proxies, so the
      benchmark harness sets it once for both.
    - ``PROXY_HOST`` — bind address (Rust binds ``0.0.0.0`` unconditionally).
    - ``PROXY_DEFAULT_TOKEN_BUDGET_MICROCENTS`` — default per-tenant ceiling.
    """

    model_config = SettingsConfigDict(
        env_prefix="PROXY_",
        env_file=".env",
        env_file_encoding="utf-8",
        case_sensitive=False,
        extra="ignore",
    )

    host: str = "0.0.0.0"
    port: int = 8080
    log_level: str = "INFO"
    # CHRONOS_MOCK_UPSTREAM is the shared upstream flag (outside the PROXY_
    # prefix) — accepting both spellings keeps `CHRONOS_MOCK_UPSTREAM=false`
    # working for a harness that runs both proxies under one environment.
    mock_upstream: bool = Field(
        default=True,
        validation_alias=AliasChoices("CHRONOS_MOCK_UPSTREAM", "PROXY_MOCK_UPSTREAM"),
    )
    default_token_budget_microcents: int = 1_000_000
    default_tenant: str = "local"
    default_trace_limit: int = 50
    max_trace_limit: int = 200
    service_name: str = "trace-vault-proxy"
    # Byte-identical to CARGO_PKG_VERSION in services/proxy-rs/Cargo.toml.
    service_version: str = "0.1.0"
    # Kept identical to lib.rs::PROXY_STEP so /health and /v1/policies report
    # the same introspection shape in both proxies (see README).
    proxy_step: str = "3-axum-proxy"


settings = Settings()