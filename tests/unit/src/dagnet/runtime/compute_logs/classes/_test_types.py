from collections.abc import Callable
from dataclasses import dataclass

from sqlbuild.runtime.compute_logs.classes.text_tee import TextComputeLogTee


@dataclass(frozen=True)
class CursorReadTestCase:
    description: str
    raw: bytes
    cursor: int
    max_bytes: int
    expected_data: bytes
    expected_cursor: int


@dataclass(frozen=True)
class InvalidIdentityTestCase:
    description: str
    invocation_id: str
    expected_error_fragment: str


@dataclass(frozen=True)
class RetentionTestCase:
    description: str
    complete_count: int
    expected_deleted_count: int
    expected_retained_count: int


@dataclass(frozen=True)
class TeeTestCase:
    description: str
    text: str
    binary: bytes
    expected_bytes: bytes


@dataclass(frozen=True)
class DiagnosticTestCase:
    description: str
    sql: str
    expected_message: bytes
    expected_absent_sql: bytes


@dataclass(frozen=True)
class DiagnosticRoutingTestCase:
    description: str
    debug: bool
    include_sql_text: bool
    expected_sql_in_diagnostics: bool
    expected_internal_console_count: int
    expected_plain_console_count: int
    expected_structured_console_count: int
    expected_sql_run_id: str | None
    expected_sql_statement_id: str | None


@dataclass(frozen=True)
class PartialWriteTestCase:
    description: str
    sink_result: int | None
    expected_result: int
    expected_bytes: bytes


@dataclass(frozen=True)
class CaptureOutcomeTestCase:
    description: str
    outcome: str
    expected_exit_code: int
    expected_error_type: type[BaseException] | None


@dataclass(frozen=True)
class RecoveryTestCase:
    description: str
    initial_bytes: bytes
    retry_bytes: bytes
    expected_bytes: bytes
    expected_complete: bool


@dataclass(frozen=True)
class PathSafetyTestCase:
    description: str
    alias_kind: str
    expected_error_fragment: str


@dataclass(frozen=True)
class CaptureWriteFailureTestCase:
    description: str
    stream_name: str
    expected_exit_code: int
    expected_channels: tuple[str, ...]


@dataclass(frozen=True)
class LateStreamWriteTestCase:
    description: str
    captured_text: str
    late_text: str
    expected_sink_text: str
    expected_captured_byte_count: int


@dataclass(frozen=True)
class TeeStorageFailureTestCase:
    description: str
    writes: tuple[str, ...]
    expected_sink_writes: tuple[str, ...]
    expected_failure_count: int


@dataclass(frozen=True)
class DetachedTeeTestCase:
    description: str
    text: str
    binary: bytes
    expected_append_count: int


@dataclass(frozen=True)
class ConcurrentWriterTestCase:
    description: str
    write_first: Callable[[TextComputeLogTee, str], object]
    first: str
    second: str
    expected_bytes: bytes
