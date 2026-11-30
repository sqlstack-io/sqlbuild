from dataclasses import dataclass

from sqlbuild.executor.scheduling.types import ExecutionStatus


@dataclass(frozen=True)
class FirstFailureDetailsTestCase:
    description: str
    step_outcomes: tuple[tuple[ExecutionStatus, str | None, str | None, str | None], ...]
    fallback_code: str | None
    expected_error_code: str | None
    expected_error_help: str | None
    expected_error_message: str | None


@dataclass(frozen=True)
class LocalScenarioSqlTestCase:
    description: str
    source_dialect: str | None
    sql: str
    expected_sql: str


@dataclass(frozen=True)
class LocalScenarioRefusalTestCase:
    description: str
    source_dialect: str
    expected_reasons: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class CanonicalJsonTestCase:
    """JSON text and the canonical text equal values of it share."""

    description: str
    text: str | None
    expected_canonical: str | None
