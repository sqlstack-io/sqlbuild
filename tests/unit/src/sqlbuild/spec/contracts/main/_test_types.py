from __future__ import annotations

from dataclasses import dataclass, field

from sqlbuild._native import (
    AuthoredTimeTravelRetention,
    CollectionRendering,
    ExecutionLimitsConfig,
    LoaderDestinationParts,
    LocalConfig,
    LocalTargetConfig,
    MissingMigrationOriginPolicy,
    ProjectConfig,
    TargetConfig,
)


@dataclass(frozen=True)
class EffectiveCollectionRenderingResolutionTestCase:
    description: str
    project_config: ProjectConfig
    declaration_override: CollectionRendering | None
    expected_collection_rendering: CollectionRendering


@dataclass(frozen=True)
class TargetRetentionResolutionTestCase:
    description: str
    project_config: ProjectConfig
    local_config: LocalConfig
    target_name: str
    expected_default: AuthoredTimeTravelRetention | None
    expected_by_materialization: dict[str, AuthoredTimeTravelRetention] = field(
        default_factory=dict
    )


@dataclass(frozen=True)
class ExecutionLimitsResolutionTestCase:
    description: str
    project_config: ProjectConfig
    local_config: LocalConfig
    target_name: str
    expected_limits: ExecutionLimitsConfig


@dataclass(frozen=True)
class LoaderDestinationPartsTestCase:
    description: str
    destination: str
    default_database: str | None
    default_schema: str | None
    expected_parts: LoaderDestinationParts


@dataclass(frozen=True)
class InvalidLoaderDestinationTestCase:
    description: str
    destination: str
    expected_error_fragment: str


@dataclass(frozen=True)
class MissingOriginPolicyResolutionTestCase:
    description: str
    project_config: ProjectConfig
    local_config: LocalConfig
    target_name: str
    expected_policy: MissingMigrationOriginPolicy


@dataclass(frozen=True)
class TargetWarehousesResolutionTestCase:
    description: str
    project_target: TargetConfig
    local_target: LocalTargetConfig
    expected_warehouses: dict[str, str]
    expected_groups: tuple[str | None, str | None, str | None]


@dataclass(frozen=True)
class TargetConnectionDefaultTestCase:
    description: str
    project_config: ProjectConfig
    local_config: LocalConfig
    expected_connection_name: str | None
    expected_inline_connection: dict[str, object] = field(default_factory=dict)


@dataclass(frozen=True)
class AmbiguousTargetConnectionTestCase:
    description: str
    project_config: ProjectConfig
    local_config: LocalConfig
    expected_error_fragment: str


@dataclass(frozen=True)
class FullTargetResolutionTestCase:
    """A project target setting every field, merged with an empty local target."""

    description: str
    project_target: TargetConfig
    expected_target: TargetConfig


@dataclass(frozen=True)
class ScenarioNamespaceConfigTestCase:
    description: str
    project: str
    local: str
    expected_value: str


@dataclass(frozen=True)
class InvalidScenarioNamespaceConfigTestCase:
    description: str
    filename: str
    value_toml: str
    expected_error: str = "scenario.run_namespace must be 1–128"
