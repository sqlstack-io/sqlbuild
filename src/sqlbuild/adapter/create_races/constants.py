"""Create race constants."""

import re

IDEMPOTENT_CREATE_PATTERN: re.Pattern[str] = re.compile(
    r"\A(?:\s*(?:--[^\n]*(?:\n|\Z)|/\*.*?\*/))*\s*"
    r"(?:IF\s+NOT\s+EXISTS\s*\(|CREATE\s+(?:UNIQUE\s+)?(?:SCHEMA|DATABASE|TABLE|INDEX)\s+IF\s+NOT\s+EXISTS\b)",
    re.IGNORECASE | re.DOTALL,
)
CREATE_RACE_ATTEMPTS: int = 4
CREATE_RACE_PAUSE_SECONDS: float = 0.1
DUCKDB_CREATE_RACE_CONFLICTS: tuple[str, ...] = ("write-write conflict",)
STATEMENT_SEPARATOR: str = ";"
