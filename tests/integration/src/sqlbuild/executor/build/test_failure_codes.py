"""A failed node records the code of its failure path, in `--json` and in Recall."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import duckdb
import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.build.constants import BUILD_CLONE_KIND_MISMATCH_CODE
from tests.integration.src.sqlbuild.cli.commands.main.loads.helpers import CliRun, run_sqb
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files
from tests.integration.src.sqlbuild.executor.build._test_types import FailureCodeTestCase

_NO_ROWS_LOADER: str = """\
from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def raw_shipments(ctx):
    '''Shipments from the carrier.'''
    return None
"""
_PROJECT: str = (
    'name = "fulfilment"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "warehouse.duckdb"\n\n'
    '[targets.prod]\nschema = "prod"\n\n[targets.prod.clone]\nallow_as_clone_origin = true\n'
    "allow_as_clone_destination = false\n\n"
    '[targets.dev]\nschema = "dev"\n\n[targets.dev.clone]\nallow_as_clone_origin = true\n'
    "allow_as_clone_destination = true\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        FailureCodeTestCase(
            description="cloning a table model from an origin view is N008",
            files={
                "sqlbuild_project.toml": _PROJECT,
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Orders.", materialized table);\nSELECT 1 AS order_id\n'
                ),
            },
            setup_sql=(
                "CREATE SCHEMA prod",
                "CREATE SCHEMA dev",
                "CREATE VIEW prod.fact_orders AS SELECT 1 AS order_id",
            ),
            command=("clone", "--from", "prod", "--select", "fact_orders"),
            zero_copy_clone=True,
            expected_node="fact_orders",
            expected_code=BUILD_CLONE_KIND_MISMATCH_CODE,
        ),
        FailureCodeTestCase(
            description="a loader's own read error keeps its code instead of N001",
            files={
                "sqlbuild_project.toml": _PROJECT,
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_shipments\n"
                    "    description: Shipments from the carrier.\n    managed: true\n"
                ),
                "python/nodes/loaders/raw/loader.py": _NO_ROWS_LOADER,
                "python/nodes/loaders/raw/__init__.py": "from .loader import raw_shipments\n",
            },
            setup_sql=(),
            command=("build",),
            zero_copy_clone=False,
            expected_node="raw_shipments",
            expected_code=ExecutorInputError.code,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_coded_failure_when_running_then_json_and_recall_carry_its_code(
    test_case: FailureCodeTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    project_dir: Path = tmp_path / "project"
    write_files(project_dir=project_dir, files=test_case.files)
    with duckdb.connect(str(project_dir / "warehouse.duckdb")) as connection:
        for statement in test_case.setup_sql:
            _ = connection.execute(statement)
    monkeypatch.setattr(
        DuckDbAdapter, "supports_zero_copy_clone", lambda _self: test_case.zero_copy_clone
    )

    json_output: Path = tmp_path / "result.json"
    run: CliRun = run_sqb(
        project_dir=project_dir,
        args=(*test_case.command, "--json-output", str(json_output)),
        capsys=capsys,
    )
    recalled: CliRun = run_sqb(
        project_dir=project_dir,
        args=(
            "recall",
            "query",
            "--json",
            "--no-limit",
            "SELECT resource_name, error_code FROM events "
            "WHERE event_type = 'resource_attempt_failed'",
        ),
        capsys=capsys,
    )

    assert run.exit_code == 1, run.output
    assets: dict[str, tuple[str, Any]] = {
        asset["name"]: (asset["status"], asset.get("error_code"))
        for asset in json.loads(json_output.read_text())["assets"]
    }
    assert assets == {test_case.expected_node: ("failed", test_case.expected_code)}, run.output
    assert json.loads(recalled.stdout)["rows"] == [
        [test_case.expected_node, test_case.expected_code]
    ], recalled.output
