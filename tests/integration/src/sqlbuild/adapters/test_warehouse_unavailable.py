"""A warehouse container that can't start skips its tests locally and fails them in CI."""

from __future__ import annotations

import os
import re
import subprocess
import sys

import pytest

from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT
from tests.integration.src.sqlbuild.adapters._test_types import WarehouseUnavailableTestCase

_UNREACHABLE_DOCKER: str = "unix:///nonexistent/docker.sock"
_SUMMARY_COUNT: re.Pattern[str] = re.compile(r"\d+ (passed|failed|skipped|error|warning)s?\b")
_IGNORED_OUTCOMES: frozenset[str] = frozenset({"warning"})
_CLICKHOUSE: str = "Docker not available for ClickHouse testcontainer"
_POSTGRES: str = "Docker not available for Postgres testcontainer"
_HISTORY: str = "Docker not available for PostgreSQL execution history"
_CLICKHOUSE_INTEGRATION: str = (
    "tests/integration/src/sqlbuild/adapters/clickhouse/test_run_statements.py"
)
_CLICKHOUSE_E2E: str = (
    "tests/e2e/src/sqlbuild/cli/commands/main/clickhouse/test_clickhouse_layout.py"
)
_POSTGRES_INTEGRATION: str = (
    "tests/integration/src/sqlbuild/adapters/postgres/test_run_statements.py"
)
_POSTGRES_E2E: str = "tests/e2e/src/sqlbuild/cli/commands/main/postgres/test_kept_grants.py"
_HISTORY_INTEGRATION: str = (
    "tests/integration/src/sqlbuild/runtime/execution_history/test_postgres_execution_history.py"
)


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseUnavailableTestCase(
            description="ClickHouse integration: CI fails with the container's error",
            test_file=_CLICKHOUSE_INTEGRATION,
            in_ci="true",
            expected_outcomes=frozenset({"error"}),
            expected_reason=_CLICKHOUSE,
        ),
        WarehouseUnavailableTestCase(
            description="ClickHouse E2E: CI fails with the container's error",
            test_file=_CLICKHOUSE_E2E,
            in_ci="true",
            expected_outcomes=frozenset({"error"}),
            expected_reason=_CLICKHOUSE,
        ),
        WarehouseUnavailableTestCase(
            description="PostgreSQL integration: CI fails with the container's error",
            test_file=_POSTGRES_INTEGRATION,
            in_ci="true",
            expected_outcomes=frozenset({"error"}),
            expected_reason=_POSTGRES,
        ),
        WarehouseUnavailableTestCase(
            description="PostgreSQL E2E: CI fails with the container's error",
            test_file=_POSTGRES_E2E,
            in_ci="true",
            expected_outcomes=frozenset({"error"}),
            expected_reason=_POSTGRES,
        ),
        WarehouseUnavailableTestCase(
            description="PostgreSQL execution history: CI fails with the container's error",
            test_file=_HISTORY_INTEGRATION,
            in_ci="true",
            expected_outcomes=frozenset({"passed", "error"}),
            expected_reason=_HISTORY,
        ),
        WarehouseUnavailableTestCase(
            description="ClickHouse integration: a local run without Docker skips",
            test_file=_CLICKHOUSE_INTEGRATION,
            in_ci="false",
            expected_outcomes=frozenset({"skipped"}),
            expected_reason=_CLICKHOUSE,
        ),
        WarehouseUnavailableTestCase(
            description="ClickHouse E2E: a local run without Docker skips",
            test_file=_CLICKHOUSE_E2E,
            in_ci="false",
            expected_outcomes=frozenset({"skipped"}),
            expected_reason=_CLICKHOUSE,
        ),
        WarehouseUnavailableTestCase(
            description="PostgreSQL integration: a local run without Docker skips",
            test_file=_POSTGRES_INTEGRATION,
            in_ci="false",
            expected_outcomes=frozenset({"skipped"}),
            expected_reason=_POSTGRES,
        ),
        WarehouseUnavailableTestCase(
            description="PostgreSQL E2E: a local run without Docker skips",
            test_file=_POSTGRES_E2E,
            in_ci="false",
            expected_outcomes=frozenset({"skipped"}),
            expected_reason=_POSTGRES,
        ),
        WarehouseUnavailableTestCase(
            description="PostgreSQL execution history: a local run without Docker skips",
            test_file=_HISTORY_INTEGRATION,
            in_ci="false",
            expected_outcomes=frozenset({"passed", "skipped"}),
            expected_reason=_HISTORY,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_container_that_cannot_start_when_testing_then_ci_fails_and_local_runs_skip(
    test_case: WarehouseUnavailableTestCase,
) -> None:
    environment: dict[str, str] = {
        **os.environ,
        "GITHUB_ACTIONS": test_case.in_ci,
        "DOCKER_HOST": _UNREACHABLE_DOCKER,
    }
    _ = environment.pop("SQLBUILD_TEST_CLICKHOUSE_PORT", None)
    result: subprocess.CompletedProcess[str] = subprocess.run(
        [sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", "-rsE", "--tb=line"]
        + [test_case.test_file],
        cwd=REPO_ROOT,
        env=environment,
        capture_output=True,
        text=True,
        timeout=300,
        check=False,
    )
    summary: str = result.stdout.strip().splitlines()[-1]
    outcomes: frozenset[str] = frozenset(_SUMMARY_COUNT.findall(summary)) - _IGNORED_OUTCOMES

    assert outcomes == test_case.expected_outcomes, result.stdout[-4000:]
    assert test_case.expected_reason in result.stdout, result.stdout[-4000:]
