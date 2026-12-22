from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import (
    RemovedConfigTestCase,
    RemovedInterfaceTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        RemovedInterfaceTestCase(
            "clone lock flag removed",
            ("clone", "--from", "local", "--skip-locked"),
            "unrecognized arguments: --skip-locked",
        ),
        RemovedInterfaceTestCase("promote removed", ("promote",), "invalid choice: 'promote'"),
        RemovedInterfaceTestCase("rollback removed", ("rollback",), "invalid choice: 'rollback'"),
        RemovedInterfaceTestCase(
            "reconcile removed", ("reconcile",), "invalid choice: 'reconcile'"
        ),
        RemovedInterfaceTestCase("state removed", ("state",), "invalid choice: 'state'"),
        RemovedInterfaceTestCase(
            "plan environment removed",
            ("plan", "--virtual-env"),
            "unrecognized arguments: --virtual-env",
        ),
        RemovedInterfaceTestCase(
            "plan stale upstreams removed",
            ("plan", "--include-stale-upstreams"),
            "unrecognized arguments: --include-stale-upstreams",
        ),
        RemovedInterfaceTestCase(
            "plan changes only removed",
            ("plan", "--changes-only"),
            "unrecognized arguments: --changes-only",
        ),
        RemovedInterfaceTestCase(
            "build environment removed",
            ("build", "--virtual-env"),
            "unrecognized arguments: --virtual-env",
        ),
        RemovedInterfaceTestCase(
            "build stale upstreams removed",
            ("build", "--include-stale-upstreams"),
            "unrecognized arguments: --include-stale-upstreams",
        ),
        RemovedInterfaceTestCase(
            "build changes only removed",
            ("build", "--changes-only"),
            "unrecognized arguments: --changes-only",
        ),
        RemovedInterfaceTestCase(
            "partial diff removed",
            ("diff", "--allow-partial-diff"),
            "unrecognized arguments: --allow-partial-diff",
        ),
        RemovedInterfaceTestCase(
            "retired SQL validation flag",
            ("compile", "--no-sql-validation"),
            "unrecognized arguments: --no-sql-validation",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_removed_interface_when_running_cli_then_reports_unknown_argument(
    test_case: RemovedInterfaceTestCase, tmp_path: Path
) -> None:
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=tmp_path
    )
    assert result.returncode == test_case.expected_exit_code
    assert test_case.expected_error in result.stdout + result.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RemovedConfigTestCase(
            description="enabled virtual setting",
            content="[settings]\nvirtual_environments = true\n",
            expected_error="settings contains unknown key(s): virtual_environments",
        ),
        RemovedConfigTestCase(
            description="removed unchanged default",
            content='[defaults]\nrun_despite_unchanged = "always"\n',
            expected_error="[defaults] contains unknown key(s): run_despite_unchanged",
        ),
        RemovedConfigTestCase(
            description="removed unchanged path default",
            content='[path_defaults.staging]\nrun_despite_unchanged = "30d"\n',
            expected_error="path_defaults['staging'] contains unknown key(s): run_despite_unchanged",
        ),
        RemovedConfigTestCase(
            description="removed unchanged MODEL field",
            content="MODEL (description 'Test model.', materialized table, run_despite_unchanged always); SELECT 1 AS order_id",
            expected_error="has unsupported keys: run_despite_unchanged",
            filename="sql/models/orders.sql",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="disabled virtual setting",
            content="[settings]\nvirtual_environments = false\n",
            expected_error="settings contains unknown key(s): virtual_environments",
        ),
        RemovedConfigTestCase(
            description="changes only setting",
            content="[settings]\nchanges_only = false\n",
            expected_error="settings contains unknown key(s): changes_only",
        ),
        RemovedConfigTestCase(
            description="target changes only",
            content="[targets.dev]\nchanges_only = false\n",
            expected_error="targets.dev contains unknown key(s): changes_only",
        ),
        RemovedConfigTestCase(
            description="target state",
            content="[targets.dev.state]\nbackend = 'duckdb'\n",
            expected_error="targets.dev contains unknown key(s): state",
        ),
        RemovedConfigTestCase(
            description="checkpoint retention",
            content="[janitor]\nmax_checkpoints = 20\n",
            expected_error="janitor contains unknown key(s): max_checkpoints",
        ),
        RemovedConfigTestCase(
            description="retired exporter section",
            content='[event_exporters]\nmin_severity = "info"\n',
            expected_error="the top level contains unknown key(s): event_exporters",
        ),
        RemovedConfigTestCase(
            description="retired concurrency setting",
            content="[settings]\nmax_concurrency = 4\n",
            expected_error="settings contains unknown key(s): max_concurrency",
        ),
        RemovedConfigTestCase(
            description="retired SQL validation setting",
            content="[settings]\nsql_validation = false\n",
            expected_error="settings contains unknown key(s): sql_validation",
        ),
        RemovedConfigTestCase(
            description="retired column contract setting",
            content='[settings]\ncolumn_contract_mode = "explicit"\n',
            expected_error="settings contains unknown key(s): column_contract_mode",
        ),
        RemovedConfigTestCase(
            description="retired SQL validation MODEL field",
            content="MODEL (description 'Test model.', materialized table, sql_validation false); SELECT 1 AS order_id",
            expected_error="has unsupported keys: sql_validation",
            filename="sql/models/orders.sql",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="retired scenario snapshot setting",
            content="[scenario]\nsnapshot_limits = { rows = 10 }\n",
            expected_error="scenario contains unknown key(s): snapshot_limits",
        ),
        RemovedConfigTestCase(
            description="retired dbt replay setting",
            content="[dbt]\nreplay_on_change = true\n",
            expected_error="dbt contains unknown key(s): replay_on_change",
        ),
        RemovedConfigTestCase(
            description="flat ClickHouse layout MODEL field",
            content="MODEL (description 'Test model.', materialized table, engine 'MergeTree'); SELECT 1 AS order_id",
            expected_error="has unsupported keys: engine",
            filename="sql/models/orders.sql",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="retired cursor filter inputs",
            content='[path_defaults.staging]\ncursor_filter_inputs = { orders = "event_time" }\n',
            expected_error="path_defaults['staging'] contains unknown key(s): cursor_filter_inputs",
        ),
        RemovedConfigTestCase(
            description="retired recall connection",
            content='[recall]\nconnection = "history"\n',
            expected_error="recall contains unknown key(s): connection",
        ),
        RemovedConfigTestCase(
            description="local enabled virtual setting",
            content="[settings]\nvirtual_environments = true\n",
            expected_error="settings contains unknown key(s): virtual_environments",
            filename="sqlbuild_local.toml",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="local disabled virtual setting",
            content="[settings]\nvirtual_environments = false\n",
            expected_error="settings contains unknown key(s): virtual_environments",
            filename="sqlbuild_local.toml",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="local changes only setting",
            content="[settings]\nchanges_only = false\n",
            expected_error="settings contains unknown key(s): changes_only",
            filename="sqlbuild_local.toml",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="local target changes only",
            content="[targets.dev]\nchanges_only = false\n",
            expected_error="targets.dev contains unknown key(s): changes_only",
            filename="sqlbuild_local.toml",
            prefix="",
        ),
        RemovedConfigTestCase(
            description="local target state",
            content="[targets.dev.state]\nbackend = 'duckdb'\n",
            expected_error="targets.dev contains unknown key(s): state",
            filename="sqlbuild_local.toml",
            prefix="",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_retired_config_when_running_cli_then_refuses_it_as_an_unknown_key(
    test_case: RemovedConfigTestCase, tmp_path: Path
) -> None:
    files: dict[str, str] = {
        "sqlbuild_project.toml": 'name = "orders"\nadapter = "duckdb"\n',
        "sql/models/orders.sql": "MODEL (description 'Test model orders.', materialized view);\nSELECT 1 AS order_id",
    }
    files[test_case.filename] = test_case.prefix + test_case.content
    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="removed_config", repo_files=files
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan"), project_dir=project
    )
    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_error in output
    assert "were removed" not in output
    assert "was replaced" not in output


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
