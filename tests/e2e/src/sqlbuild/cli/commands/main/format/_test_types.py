"""Test case types for format command performance guards."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class RuleFixTestCase:
    description: str
    sql: str
    expected_status: str
    expected_code: str
    expected_returncode: int
    expected_unchanged: bool
    expected_with: bool


@dataclass(frozen=True)
class RuleFixPerformanceTestCase:
    description: str
    width: int
    depth: int
    expected_with: bool = False


@dataclass(frozen=True)
class FormatPerformanceGuardTestCase:
    """One generated format workload and its performance budgets."""

    description: str
    model_count: int
    test_count: int
    expected_test_file_count: int
    expected_typed_null_candidate_count: int
    expected_max_elapsed_seconds: float
    expected_max_format_seconds: float
    hard_ceiling_seconds: float
    expected_returncode: int
    additional_arguments: tuple[str, ...] = ()


@dataclass(frozen=True)
class FormatScalingGuardTestCase:
    """One doubling profile for selected format workloads."""

    description: str
    test_counts: tuple[int, ...]
    model_count: int
    expected_max_doubling_ratio: float
    expected_max_largest_elapsed_seconds: float
    hard_ceiling_seconds: float
    expected_returncode: int


@dataclass(frozen=True)
class ExampleProjectFormatTestCase:
    """One repository example project that formatting must leave semantically unchanged."""

    description: str
    relative_path: str
    expected_format_exit_code: int = 0


@dataclass(frozen=True)
class ModelFormatPerformanceTestCase:
    """One generated unformatted model workload and its format budgets."""

    description: str
    model_count: int
    large_model_lines: int
    expected_file_count: int
    expected_max_format_seconds: float
    expected_max_elapsed_seconds: float
    hard_ceiling_seconds: float
    expected_returncode: int = 1


@dataclass(frozen=True)
class ModelFormatScalingTestCase:
    """One doubling profile for unformatted model formatting."""

    description: str
    model_counts: tuple[int, ...]
    expected_max_doubling_ratio: float
    hard_ceiling_seconds: float
    expected_returncode: int = 1


@dataclass(frozen=True)
class TokenPreservationFormatTestCase:
    """One authored model and the exact text formatting must write for it."""

    description: str
    project_toml: str
    model_name: str
    authored_sql: str
    expected_sql: str


@dataclass(frozen=True)
class TokenPreservationBuildTestCase:
    """One authored model whose formatted form must build with exact column names and rows."""

    description: str
    authored_sql: str
    expected_sql: str
    expected_columns: list[str]
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class FormatParallelDeterminismTestCase:
    """One format mode whose output must not depend on how many worker threads run it."""

    description: str
    arguments: tuple[str, ...]
    expected_returncode: int


@dataclass(frozen=True)
class FormatCacheEndToEndTestCase:
    """A generated project checked cold, warm, after an edit and after damaging the cache."""

    description: str
    model_count: int
    edited_model: str
    expected_warm_summary: str
    expected_edited_summary: str


@dataclass(frozen=True)
class DescriptionLayoutTestCase:
    """One authored model header and the header `sqb format` writes for it."""

    description: str
    header: str
    expected_header: str


@dataclass(frozen=True)
class QuoteFixTestCase:
    """Project files escaping description quotes and what `sqb format --fix` makes of them."""

    description: str
    files: dict[str, str]
    expected_fixes: list[tuple[str, str, int, str]]
    expected_starts: dict[str, str]
    expected_description: str


@dataclass(frozen=True)
class MacroLayoutTestCase:
    """One authored SQL macro file and the file `sqb format` writes for it."""

    description: str
    macro: str
    expected_macro: str


@dataclass(frozen=True)
class RefusedQuoteFixTestCase:
    """A file whose quote fix would leave other header errors, and the refused fix reported."""

    description: str
    path: str
    contents: str
    expected_fix: tuple[str, str, int, str]


@dataclass(frozen=True)
class FormatConvergenceTestCase:
    """One adapter whose `sqb format` must leave its own output unchanged on a second run."""

    description: str
    adapter: str
    expected_second_run_unchanged: bool
    expected_check_returncode: int
