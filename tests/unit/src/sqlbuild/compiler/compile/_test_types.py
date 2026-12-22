from dataclasses import dataclass, field

from sqlbuild._native import (
    DefaultsConfig,
    MaterializationDefaultsConfig,
    TargetConfig,
    TimeTravelRetentionSource,
)


@dataclass(frozen=True)
class BuildCompileInputsTestCase:
    description: str
    repo_files: dict[str, str]
    selected_target: str | None
    cli_vars: dict[str, object] | None
    run_id: str | None
    expected_model_schema_names: tuple[str | None, ...]
    expected_model_config_values: tuple[dict[str, object], ...]
    expected_model_path_defaults: tuple[str | None, ...]
    expected_seed_names: tuple[str, ...]
    expected_source_names: tuple[str, ...]
    expected_effective_target_name: str | None
    expected_effective_connection: dict[str, object]
    expected_effective_vars: dict[str, object]
    expected_source_expressions: tuple[str | None, ...] | None = None
    expected_source_relations: tuple[tuple[str | None, str | None, str | None], ...] | None = None
    expected_model_schema_descriptions: tuple[str | None, ...] | None = None
    expected_model_column_metadata: (
        tuple[
            tuple[
                tuple[
                    str,
                    str | None,
                    str | None,
                    tuple[tuple[str, dict[str, object]], ...],
                ],
                ...,
            ],
            ...,
        ]
        | None
    ) = None
    expected_effective_sql_analysis: bool = True
    expected_effective_max_concurrency: int = 1
    expected_model_query_sqls: tuple[str, ...] = field(default_factory=tuple)
    expected_model_column_nullables: tuple[tuple[bool | None, ...], ...] | None = None
    expected_test_sql_bodies: tuple[str, ...] = field(default_factory=tuple)
    expected_test_authored_cte_names: tuple[tuple[str, ...], ...] = field(default_factory=tuple)
    expected_test_mock_model_names: tuple[tuple[str, ...], ...] = field(default_factory=tuple)
    expected_test_mock_source_names: tuple[tuple[str, ...], ...] = field(default_factory=tuple)
    expected_test_mock_seed_names: tuple[tuple[str, ...], ...] = field(default_factory=tuple)
    expected_test_expected_model_names: tuple[tuple[str, ...], ...] = field(default_factory=tuple)
    expected_audit_sql_bodies: tuple[str, ...] = field(default_factory=tuple)
    expected_diagnostic_codes: tuple[str, ...] = field(default_factory=tuple)
    expected_diagnostic_messages: tuple[str, ...] = field(default_factory=tuple)
    expected_sql_function_names: tuple[str, ...] = field(default_factory=tuple)
    expected_sql_function_arguments: tuple[tuple[tuple[str, str], ...], ...] = field(
        default_factory=tuple
    )
    expected_sql_function_returns: tuple[str, ...] = field(default_factory=tuple)
    expected_sql_function_return_columns: tuple[tuple[tuple[str, str], ...], ...] = field(
        default_factory=tuple
    )
    expected_sql_function_body_sqls: tuple[str, ...] = field(default_factory=tuple)
    expected_sql_function_databases: tuple[str | None, ...] = field(default_factory=tuple)
    expected_sql_function_schemas: tuple[str | None, ...] = field(default_factory=tuple)
    expected_sql_function_logical_databases: tuple[str | None, ...] | None = None
    expected_sql_function_logical_schemas: tuple[str | None, ...] | None = None
    expected_sql_function_languages: tuple[str, ...] = field(default_factory=tuple)
    expected_sql_function_runtime_versions: tuple[str | None, ...] = field(default_factory=tuple)
    expected_sql_function_entry_points: tuple[str | None, ...] = field(default_factory=tuple)
    expected_sql_function_packages: tuple[tuple[str, ...], ...] = field(default_factory=tuple)
    expected_model_references: tuple[tuple[tuple[str, str], ...], ...] = field(
        default_factory=tuple
    )
    expected_audit_references: tuple[tuple[tuple[str, str], ...], ...] = field(
        default_factory=tuple
    )
    environment_variables: dict[str, str] = field(default_factory=dict)
    no_sql_validation: bool = False


@dataclass(frozen=True)
class BuildModelRetentionConfigTestCase:
    description: str
    defaults: DefaultsConfig
    model_header_values: dict[str, object]
    target_config: TargetConfig | None
    materialization_defaults: MaterializationDefaultsConfig
    expected_desired_days: int | None
    expected_unmanaged: bool
    expected_source: TimeTravelRetentionSource | None


@dataclass(frozen=True)
class AuthoredRetentionCompileTestCase:
    description: str
    repo_files: dict[str, str]
    expected_desired_days: int
    expected_source: TimeTravelRetentionSource


@dataclass(frozen=True)
class BuildCompileInputsErrorTestCase:
    description: str
    repo_files: dict[str, str]
    selected_target: str | None
    run_id: str | None
    expected_error_fragment: str
    expected_error_type: type[Exception] = ValueError
    environment_variables: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class BuildCompileInputsDiagnosticTestCase:
    description: str
    repo_files: dict[str, str]
    expected_diagnostics: tuple[tuple[str, str, int | None, int | None], ...]


@dataclass(frozen=True)
class BuildCompileInputsPythonHookValidationTestCase:
    description: str
    repo_files: dict[str, str]
    expected_marker_file_exists: bool


@dataclass(frozen=True)
class BuildEffectiveRuntimeConfigTestCase:
    description: str
    selected_target: str | None
    cli_vars: dict[str, object] | None
    expected_target_name: str | None
    expected_vars: dict[str, object]


@dataclass(frozen=True)
class RunIdGenerationTestCase:
    description: str
    sample_count: int
    expected_pattern: str


@dataclass(frozen=True)
class BuildModelConfigHooksTestCase:
    description: str
    default_hook: object
    path_default_hook: object
    expected_pre_hooks: object
    expected_post_hooks: object


@dataclass(frozen=True)
class SeedRefRegressionTestCase:
    description: str
    repo_files: dict[str, str]
    expected_model_count: int


@dataclass(frozen=True)
class ResolveTargetConfigTestCase:
    description: str
    expected_connection: dict[str, object]
    expected_vars: dict[str, object]
    expected_database: str
    expected_schema: str
    expected_allow_as_clone_origin: bool
    expected_allow_as_clone_destination: bool


@dataclass(frozen=True)
class CursorStartCompileInputsTestCase:
    description: str
    repo_files: dict[str, str]
    expected_cursor_start: str | int


@dataclass(frozen=True)
class CursorSafetyCompileInputsTestCase:
    description: str
    repo_files: dict[str, str]
    expected_start_max_ahead: str
    expected_start_action: str
    expected_future_max_distance: str
    expected_future_action: str


@dataclass(frozen=True)
class ResolvedConnectionCompileInputsTestCase:
    description: str
    repo_files: dict[str, str]
    resolved_connection: dict[str, object] | None
    expected_effective_connection: dict[str, object]


@dataclass(frozen=True)
class CursorStartCompileErrorTestCase:
    description: str
    repo_files: dict[str, str]
    expected_error_fragment: str


@dataclass(frozen=True)
class PreservedFunctionNamespaceTestCase:
    description: str
    expected_defaulted_namespace: tuple[str | None, str | None, str | None, str | None]
    expected_explicit_namespace: tuple[str | None, str | None, str | None, str | None]
    expected_unqualified_namespace: tuple[str | None, str | None, str | None, str | None]
    expected_unqualified_fingerprint_namespace: tuple[str | None, str | None]
    expected_physical_explicit_namespace: tuple[str | None, str | None]
    expected_physical_unqualified_namespace: tuple[str | None, str | None]
