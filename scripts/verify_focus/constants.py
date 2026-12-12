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
# Product code whose behaviour one shard's tests pin down: a change to it runs that shard on the
# pull request, as a change to the shard's own tests does.
GUARDED_CODE: dict[str, tuple[str, ...]] = {
    "build core": (
        "src/sqlbuild/executor/build/",
        "src/sqlbuild/executor/pipeline/",
        "src/sqlbuild/executor/python_nodes/",
    ),
    "integrations": ("src/sqlbuild/integrations/",),
}
