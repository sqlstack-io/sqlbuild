"""Test types for diff e2e tests."""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass(frozen=True)
class DiffCommandE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_stderr_fragments: tuple[str, ...] = field(default_factory=tuple)
    unexpected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    mutation_sql: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class SingleDiffE2ETestCase:
    """One named standalone diff behavior case."""

    description: str
    expected_exit_code: int
    expected_fragment: str


@dataclass(frozen=True)
class ReadOnlyQueryE2ETestCase:
    """One left query the read-only check refuses, with what it reports."""

    description: str
    left_query: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    adapter_file: str | None = None


@dataclass(frozen=True)
class QueryDiffOutcomeE2ETestCase:
    """One structured query-diff non-pass outcome."""

    description: str
    left_query: str
    right_query: str
    expected_exit_code: int
    expected_status: str
    expected_error_fragment: str


@dataclass(frozen=True)
class DiffKeyFailureE2ETestCase:
    description: str
    mutation_sql: tuple[str, ...]
    expected_stderr_fragment: str


@dataclass(frozen=True)
class DiffSamplingPrecedenceE2ETestCase:
    description: str
    project_limit: int
    project_seed: int
    path_limit: int
    path_seed: int
    model_limit: int
    model_seed: int
    cli_limit: int
    cli_seed: int
    expected_model_scope: str
    expected_model_exhaustive_scope: str
    expected_path_scope: str
    expected_project_scope: str
    expected_cli_scope: str
    expected_exhaustive_scope: str


@dataclass(frozen=True)
class DiffSamplingSeedE2ETestCase:
    description: str
    row_limit: int
    repeated_seed: int
    alternate_seed: int
    expected_membership_count: int


@dataclass(frozen=True)
class DiffJsonOutputE2ETestCase:
    description: str
    row_limit: int
    seed: int
    expected_status: str
    expected_scope: str
    expected_population: int
    expected_compared: int


@dataclass(frozen=True)
class DefaultFullDiffE2ETestCase:
    """One model diff without a mode flag, a defaulted TO target, or multi-value flags."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    local_config_suffix: str = ""
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_stderr_fragments: tuple[str, ...] = field(default_factory=tuple)
    unexpected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_json_status: str | None = None
    expected_json_blocked_models: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class UnkeyedExamplesE2ETestCase:
    """An unkeyed diff and the order IDs of the side-only example rows it reports."""

    description: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_from_order_ids: tuple[int, ...]
    expected_to_order_ids: tuple[int, ...]
    expected_truncated: bool
