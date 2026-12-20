from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class MotherDuckConnectionDatabaseTestCase:
    description: str
    config: dict[str, object]
    expected_database: str


@dataclass(frozen=True)
class MotherDuckReadOnlyTestCase:
    description: str
    config: dict[str, object]
    expected_error: str


@dataclass(frozen=True)
class MotherDuckAdapterDefaultsTestCase:
    description: str
    expected_default_schema: str
    expected_sql_analysis_dialect: str | None


@dataclass(frozen=True)
class MotherDuckPruneSqlTestCase:
    description: str
    database: str | None
    schema: str
    retain_versions: int
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class MotherDuckConnectErrorTestCase:
    description: str
    connect_error: str
    expected_error_type: str
    expected_help: str | None
    expected_message_fragment: str
