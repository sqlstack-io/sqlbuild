from dataclasses import dataclass

from sqlbuild.executor.scheduling.types import ExecutionStatus


@dataclass(frozen=True)
class ExecuteScenarioFixtureTestCase:
    description: str
    scenario_name: str
    expected_status: ExecutionStatus
    expected_target_relation: str
    expected_sql_fragment: str
    expected_error_fragment: str | None = None


@dataclass(frozen=True)
class ExecuteScenarioFixturesTestCase:
    description: str
    expected_result_count: int
    expected_statuses: tuple[ExecutionStatus, ...]
    expected_executed_target_count: int


@dataclass(frozen=True)
class ExecuteScenarioCleanupTestCase:
    description: str
    expected_status: ExecutionStatus
    expected_drop_targets: tuple[str, ...]
    unexpected_drop_targets: tuple[str, ...] = ()
    expected_error_fragment: str | None = None


@dataclass(frozen=True)
class ExecuteScenarioModelsTestCase:
    description: str
    expected_statuses: tuple[ExecutionStatus, ...]
    expected_model_names: tuple[str, ...]
    expected_sql_fragments: tuple[str, ...]
    expected_error_fragment: str | None = None


@dataclass(frozen=True)
class ScenarioExpectedComparisonSqlTestCase:
    description: str
    set_difference_operator: str
    expected_fragments: tuple[str, ...]
    compared_columns: tuple[str, ...] | None = None


@dataclass(frozen=True)
class ScenarioCatalogCleanupTestCase:
    description: str
    relation_types: dict[str, str]
    expected_drop_sql: tuple[str, ...]
    fail_listing: bool = False
    authoritative: bool = True
    catalog_schema: str = "scenario_schema"
    expected_listing_count: int = 1
    prefix_listing: bool = False
    expected_prefix_listings: int = 0


@dataclass(frozen=True)
class ScenarioAuxiliaryCleanupTargetTestCase:
    description: str
    model_target_name: str
    expected_max_length: int
    expected_suffixes: tuple[str, ...] = ("", "__staging", "__enforced")


@dataclass(frozen=True)
class RunningScenariosInterruptTestCase:
    description: str
    cancellable: bool
    close_uncancellable: bool
    expected_events: tuple[str, ...]
    expected_closed_connection: bool
