"""The DuckDB E2E shards and the product code each guards, for focused pull request runs."""

MAKEFILE: str = "Makefile"
SHARDS: tuple[tuple[str, str, str], ...] = (
    ("build core", "test-e2e-duckdb-build-core", "E2E_DUCKDB_BUILD_CORE_PATHS"),
    (
        "build incremental",
        "test-e2e-duckdb-build-incremental",
        "E2E_DUCKDB_BUILD_INCREMENTAL_PATHS",
    ),
    ("CLI data", "test-e2e-duckdb-cli-data", "E2E_DUCKDB_CLI_DATA_PATHS"),
    ("CLI commands", "test-e2e-duckdb-cli", "E2E_DUCKDB_CLI_PATHS"),
    ("CLI inspection", "test-e2e-duckdb-inspection", "E2E_DUCKDB_INSPECTION_PATHS"),
    ("integrations", "test-e2e-duckdb-integrations", "E2E_DUCKDB_INTEGRATIONS_PATHS"),
)
GUARDED_CODE: dict[str, tuple[str, ...]] = {
    "build core": (
        "src/sqlbuild/executor/build/",
        "pyproject.toml",
        "src/sqlbuild/executor/pipeline/",
        "src/sqlbuild/executor/python_nodes/",
    ),
    "integrations": ("src/sqlbuild/integrations/",),
    # Contract and type checks judge each warehouse's declared and built types; this shard holds
    # the offline BigQuery E2Es. Keep in sync with the SQL Server scope in verify.yml.
    "CLI commands": (
        "crates/sqlbuild-analysis/src/contracts/",
        "crates/sqlbuild-analysis/src/analysis_route/",
        "crates/sqlbuild-analysis/src/type_system/",
        "crates/sqlbuild-analysis/src/warehouse_types/",
        "crates/sqlbuild-python-compile/src/compile_driver/main/setup/checked_contracts.rs",
        "src/sqlbuild/adapter/type_system/",
    ),
}
