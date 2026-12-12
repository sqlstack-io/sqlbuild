MAKEFILE: str = """\
E2E_DUCKDB_BUILD_CORE_PATHS := \\
\ttests/e2e/build/no_tests_no_audits \\
\ttests/e2e/build/test_audit_gates.py
E2E_DUCKDB_BUILD_INCREMENTAL_PATHS := tests/e2e/build/incremental $(E2E_EXTRA)
E2E_DUCKDB_CLI_DATA_PATHS := tests/e2e/cli/data
E2E_DUCKDB_CLI_PATHS := tests/e2e/cli/commands
E2E_DUCKDB_INSPECTION_PATHS := tests/e2e/cli/inspection
E2E_DUCKDB_INTEGRATIONS_PATHS := tests/e2e/integrations
"""
ALL_TARGETS: list[str] = [
    "test-e2e-duckdb-build-core",
    "test-e2e-duckdb-build-incremental",
    "test-e2e-duckdb-cli-data",
    "test-e2e-duckdb-cli",
    "test-e2e-duckdb-inspection",
    "test-e2e-duckdb-integrations",
]
