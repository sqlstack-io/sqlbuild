from dataclasses import dataclass, field


@dataclass(frozen=True)
class RemovedInterfaceTestCase:
    description: str
    command: tuple[str, ...]
    expected_error: str
    expected_exit_code: int = 2


@dataclass(frozen=True)
class RemovedConfigTestCase:
    """A retired key, which the loader now refuses like any key it does not know."""

    description: str
    content: str
    expected_error: str
    filename: str = "sqlbuild_project.toml"
    prefix: str = 'name = "orders"\nadapter = "duckdb"\n'
    expected_exit_code: int = 1


@dataclass(frozen=True)
class TerminalPlanProgressE2ETestCase:
    description: str
    runs: int
    columns: int
    expected_screen_fragments: tuple[str, ...]
    expected_raw_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DiamondPlanE2ETestCase:
    description: str
    expected_fragments: tuple[str, ...]
    expected_max_lines_per_model: int
    unexpected_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class DiamondPlanJsonE2ETestCase:
    description: str
    expected_reasons: dict[str, str]


@dataclass(frozen=True)
class VerboseInspectionPlanE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_inspection_output: bool
    expected_json_stdout: bool


@dataclass(frozen=True)
class MissingSourceTableE2ETestCase:
    description: str
    expected_output_fragments: tuple[str, ...] = ()
    expected_recorded_source_names: tuple[str, ...] = ()
    expected_statuses: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class PlanExitCodeE2ETestCase:
    description: str
    added_files: dict[str, str]
    plan_args: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PreviewPerformanceTestCase:
    """A synced 10K-model warehouse and the budgets a warm `--changed` preview of it meets."""

    description: str
    built_share: float
    expected_unbuilt: tuple[int, int]
    expected_definition_changes: tuple[int, int]
    #: Fingerprint reads the warm preview makes in the synced copy: one per state schema.
    expected_fingerprint_reads: int
    #: Selected models analysed again against inspected source columns in the live plan.
    expected_source_rebinding: tuple[int, int]
    #: Every statement the live plan sends the warehouse, cursor batches included.
    expected_max_warehouse_statements: int


@dataclass(frozen=True)
class PlanTimingsE2ETestCase:
    description: str
    plan_args: tuple[str, ...]
    expected_first_step: str
    expected_last_step: str
    expected_steps: tuple[str, ...] = ()


@dataclass(frozen=True)
class PlanWithoutTimingsE2ETestCase:
    description: str
    plan_args: tuple[str, ...]
    expected_table_printed: bool


@dataclass(frozen=True)
class PlanFromE2ETestCase:
    """Where a DuckDB plan is asked to read warehouse state, and what it says on stderr."""

    description: str
    plan_args: tuple[str, ...]
    expected_stderr: str
    unexpected_stderr: str


@dataclass(frozen=True)
class LayoutBlocksPlanE2ETestCase:
    """A DuckDB model's MODEL header lines, and what plan and build say about its layout."""

    description: str
    header_lines: str
    expected_plan_exit_code: int
    expected_plan_fragment: str
    expected_build_exit_code: int


@dataclass(frozen=True)
class ModelSinkPlanE2ETestCase:
    """One plan of the model sinks project and the sink lines it must and must not show."""

    description: str
    setup_commands: tuple[tuple[str, ...], ...]
    plan_args: tuple[str, ...]
    expected_patterns: tuple[str, ...]
    unexpected_patterns: tuple[str, ...]
    file_edits: tuple[tuple[str, str, str], ...] = ()
    """`(path, old, new)` replacements made in the project's files before it runs."""


@dataclass(frozen=True)
class ModelSinkPlanJsonE2ETestCase:
    """One JSON plan of the model sinks project and the `sinks` rows it holds."""

    description: str
    plan_args: tuple[str, ...]
    expected_sinks: list[dict[str, object]]
    file_edits: tuple[tuple[str, str, str], ...] = ()
    """`(path, old, new)` replacements made in the project's files before it runs."""


@dataclass(frozen=True)
class ModelSinkCommandE2ETestCase:
    """One command over the model sinks project, after `setup_commands`, and what it prints."""

    description: str
    setup_commands: tuple[tuple[str, ...], ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    unexpected_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class DeferredAliasedUpstreamE2ETestCase:
    description: str
    prod_sql: str
    expected_ids: tuple[int, ...] = ()
    expected_output_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class SyncedChangedPreviewE2ETestCase:
    """Models a synced Snowflake warehouse built from older definitions; what `--changed` runs."""

    description: str
    #: The `synced_state.py` arguments naming the models built with an older definition.
    edited_arguments: tuple[str, ...]
    expected_runs: frozenset[str]
