from __future__ import annotations

from dataclasses import dataclass

from sqlbuild.executor.clone.types import CloneAction


@dataclass(frozen=True)
class CloneStreamTestCase:
    description: str
    model_names: tuple[str, ...]
    origin_schema: str
    destination_schema: str
    expected_positions: tuple[tuple[int, int], ...]
    expected_destination_relations: tuple[str, ...]


@dataclass(frozen=True)
class InterleavedCloneGraphTestCase:
    description: str
    expected_names: tuple[str, ...]
    expected_actions: tuple[CloneAction, ...]
    expected_function_statement: str
    expected_view_statement_fragment: str


@dataclass(frozen=True)
class CloneViewDependencyTestCase:
    description: str
    origin_names: tuple[str, ...]
    expected_actions: tuple[CloneAction, ...]
    expected_view_statement_count: int
    expected_view_statement_fragment: str
    expected_view_message: str | None


@dataclass(frozen=True)
class CloneFunctionDependencyTestCase:
    description: str
    expected_actions: tuple[CloneAction, ...]
    expected_function_statement_count: int
    expected_function_message: str


@dataclass(frozen=True)
class CloneSchemaPreparationTestCase:
    description: str
    destination_schema: str
    fingerprint_schema: str
    expected_schema_statements: tuple[str, ...]


@dataclass(frozen=True)
class PrephaseCloneItemRowTestCase:
    description: str
    action: str
    status: str
    expected_label: str
    expected_status: str


@dataclass(frozen=True)
class CloneRunIdentityTestCase:
    description: str
    expected_run_id: str
    expected_operation_names: tuple[str, ...]
    expected_resource_terminal: str


@dataclass(frozen=True)
class CloneDestinationTableTypeTestCase:
    description: str
    model_names: tuple[str, ...]
    transient_model_names: frozenset[str]
    expected_clone_statements: tuple[str, ...]


@dataclass(frozen=True)
class CloneConcurrencyTestCase:
    description: str
    table_count: int
    concurrency: int
    parties: int
    expected_peak: int
    expected_opened: int


@dataclass(frozen=True)
class CloneFailureTestCase:
    description: str
    table_count: int
    refused_connection: int
    expected_reported: int


@dataclass(frozen=True)
class CloneOrderingTestCase:
    description: str
    concurrency: int
    expected_before: tuple[tuple[tuple[str, str], tuple[str, str]], ...]
