"""Service configuration via pydantic-settings.

Every value is read from an environment variable prefixed with ``REPLAY_``
(optionally from a local ``.env`` file) and falls back to a safe default so
the service boots with zero configuration.
"""

from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    """Replay service settings (``REPLAY_*`` environment variables).

    Safe defaults match the root ``.env.example`` keys from the Step 1 plan:
    ``REPLAY_GOLDEN_TRAJECTORIES_DIR`` and ``REPLAY_DIFF_THRESHOLD``.
    """

    model_config = SettingsConfigDict(
        env_prefix="REPLAY_",
        env_file=".env",
        env_file_encoding="utf-8",
        case_sensitive=False,
        extra="ignore",
    )

    host: str = "0.0.0.0"
    port: int = 8000
    log_level: str = "INFO"
    golden_trajectories_dir: str = "services/replay-py/golden"
    diff_threshold: float = 0.01


settings = Settings()
