from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class ProcessReportingFailureTestCase:
    description: str
    failure_stage: str
    expected_tracker: bool
    expected_error_type: type[BaseException] | None = None


@dataclass(frozen=True)
class InternalLoggerTestCase:
    description: str
    logger_name: str
    expected_internal: bool


@dataclass(frozen=True)
class UnknownKeywordTestCase:
    description: str
    function_name: str
    arguments: dict[str, object]
    expected_message_fragment: str


@dataclass(frozen=True)
class SqlRecordNamesTestCase:
    description: str
    sql: str
    action: str
    intent: str
    query_id: str
    expected_message: str
    expected_fields: dict[str, object]


@dataclass(frozen=True)
class SharedClassModuleTestCase:
    description: str
    class_name: str
    expected_module: str
