from dataclasses import dataclass


@dataclass(frozen=True)
class VerboseCommandTestCase:
    """One command that supports verbose output."""

    description: str
    expected_argv: tuple[str, ...]


@dataclass(frozen=True)
class AuditConcurrencyParsingTestCase:
    description: str
    argv: tuple[str, ...]
    environment_value: str | None
    expected_concurrency: int | None
    expected_exit_code: int | None


@dataclass(frozen=True)
class VersionFlagTestCase:
    """One --version invocation shape."""

    description: str
    argv: tuple[str, ...]
    expected_exit_code: int


@dataclass(frozen=True)
class QueryDiffParsingTestCase:
    description: str
    argv: tuple[str, ...]
    expected_left_query: str | None
    expected_right_query: str | None
    expected_keys: tuple[str, ...]
    expected_unkeyed: bool


@dataclass(frozen=True)
class GlobalFlagPlacementTestCase:
    """One placement of the flags every command accepts."""

    description: str
    argv: tuple[str, ...]
    expected_debug: bool
    expected_no_color: bool
    expected_project_dir: str | None


@dataclass(frozen=True)
class BareSelectorTestCase:
    """Selectors written without --select, and the command the refusal tells the user to run."""

    description: str
    argv: tuple[str, ...]
    expected_command: str
    expected_exit_code: int = 2


@dataclass(frozen=True)
class OutputFormatAliasTestCase:
    """A --json alias for a command whose output format is chosen with --format."""

    description: str
    argv: tuple[str, ...]
    format_attribute: str
    expected_format: str


@dataclass(frozen=True)
class RejectedArgumentsTestCase:
    """Arguments the parser must reject with a usage error."""

    description: str
    argv: tuple[str, ...]
    expected_message: str


@dataclass(frozen=True)
class DbtProjectDirParsingTestCase:
    """A dbt command whose --project-dir belongs to dbt rather than SQLBuild."""

    description: str
    argv: tuple[str, ...]
    expected_dbt_project_dir: str | None
    expected_dbt_args: tuple[str, ...]
    expected_no_color: bool


@dataclass(frozen=True)
class UntypedCursorParsingTestCase:
    """Untyped --start-cursor/--end-cursor flags kept raw for the planner to type."""

    description: str
    argv: tuple[str, ...]
    expected_start: str | None
    expected_end: str | None


@dataclass(frozen=True)
class ChoiceListTestCase:
    """One option whose choices come from a Python enum."""

    description: str
    argv: tuple[str, ...]
    option: str
    expected_choices: tuple[str, ...]


@dataclass(frozen=True)
class VarsRejectionTestCase:
    """One invalid --vars value and the error it reports."""

    description: str
    vars_value: str
    expected_message: str


@dataclass(frozen=True)
class TypedValueTestCase:
    """One accepted command line and the typed value an attribute ends with."""

    description: str
    argv: tuple[str, ...]
    attribute: str
    expected_value: object


@dataclass(frozen=True)
class HelpOutputTestCase:
    """One help request and how its output starts."""

    description: str
    argv: tuple[str, ...]
    expected_usage: str
