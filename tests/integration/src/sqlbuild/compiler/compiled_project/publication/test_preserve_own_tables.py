"""SQLBuild's own tables reach the server from where a served target keeps them."""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    OwnTablesAuditServerTestCase,
    PreservedOwnTablesServerTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    cost_adapter_source,
    duckdb_attached_warehouse_connection,
    duckdb_warehouse_connection,
    location_process,
    postgres_warehouse_connection,
    preserve_project_toml,
    snapshot_api,
    wait_for_generation,
    wait_for_mirrored_rows,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        PreservedOwnTablesServerTestCase(
            description="DuckDB",
            base_adapter="duckdb",
            warehouse_connection=duckdb_warehouse_connection,
            expected_state_schema="sqlbuild_state",
        ),
        PreservedOwnTablesServerTestCase(
            description="DuckDB with a model in another database's own-tables schema",
            base_adapter="duckdb",
            warehouse_connection=duckdb_attached_warehouse_connection,
            expected_state_schema="sqlbuild_state",
            extra_models={
                "sql/models/archived_orders.sql": (
                    "MODEL (description 'Archived orders.', database other, schema sqlbuild_state);"
                    "\nSELECT 1 AS order_id\n"
                )
            },
        ),
        PreservedOwnTablesServerTestCase(
            description="PostgreSQL",
            base_adapter="postgres",
            warehouse_connection=postgres_warehouse_connection,
            expected_state_schema="sqlbuild_state",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_served_preserve_target_when_a_build_records_costs_then_the_server_mirrors_them(
    test_case: PreservedOwnTablesServerTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    executable: str = str(Path(sys.executable).with_name("sqb"))
    with test_case.warehouse_connection() as connection_lines:
        write_files(
            project_dir=project,
            files={
                "sqlbuild_project.toml": preserve_project_toml(
                    f"{test_case.base_adapter}_costs", connection_lines
                ),
                "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n",
                **test_case.extra_models,
                f"python/adapters/{test_case.base_adapter}_costs.py": cost_adapter_source(
                    test_case.base_adapter
                ),
            },
        )
        build: subprocess.CompletedProcess[str] = subprocess.run(
            [executable, "--no-color", "--project-dir", str(project), "build"],
            capture_output=True,
            text=True,
            check=False,
        )
        assert build.returncode == 0, build.stdout + build.stderr
        write_files(
            project_dir=project,
            files={
                "sqlbuild_project.toml": preserve_project_toml(
                    test_case.base_adapter, connection_lines
                )
            },
        )
        with snapshot_api(tmp_path / "control") as api:
            log: Path = tmp_path / "location.log"
            with location_process(
                [
                    executable,
                    "--project-dir",
                    str(project),
                    "location-worker",
                    "serve",
                    "--server",
                    api.url,
                    "--location-id",
                    api.location_id,
                    "--target",
                    "development",
                ],
                log,
                tmp_path / "location.stdout",
                env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
            ) as location:
                _ = wait_for_generation(api, "development", 1, location, log)
                costs: list[dict[str, Any]] = wait_for_mirrored_rows(
                    tmp_path / "control/.sqlbuild/control.sqlite3",
                    "sqb_warehouse_resource_costs",
                    1,
                    location,
                    log,
                )

    assert {cost["state_schema"] for cost in costs} == {test_case.expected_state_schema}
    assert ("model", "orders") in {(cost["resource_type"], cost["resource_name"]) for cost in costs}


@pytest.mark.parametrize(
    "test_case",
    [
        OwnTablesAuditServerTestCase(
            description="a per-model schema keeps history in the adapter's default schema",
            target_schema="${CTX:model.schema}",
            expected_state_schema="main",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_models_outside_any_target_schema_when_a_build_audits_then_the_server_mirrors_history_from_the_own_tables_place(
    test_case: OwnTablesAuditServerTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    executable: str = str(Path(sys.executable).with_name("sqb"))
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\ndefault_target = "development"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                "[targets.development]\n"
                f'schema = "{test_case.target_schema}"\n'
                '[defaults]\nmaterialized = "table"\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', schema sales,\n"
                "  columns (order_id (audits [not_null])),\n);\nSELECT 1 AS order_id\n"
            ),
        },
    )
    build: subprocess.CompletedProcess[str] = subprocess.run(
        [executable, "--no-color", "--project-dir", str(project), "build"],
        capture_output=True,
        text=True,
        check=False,
    )
    assert build.returncode == 0, build.stdout + build.stderr
    with snapshot_api(tmp_path / "control") as api:
        log: Path = tmp_path / "location.log"
        with location_process(
            [
                executable,
                "--project-dir",
                str(project),
                "location-worker",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location:
            _ = wait_for_generation(api, "development", 1, location, log)
            audits: list[dict[str, Any]] = wait_for_mirrored_rows(
                tmp_path / "control/.sqlbuild/control.sqlite3",
                "sqb_warehouse_audit_results",
                1,
                location,
                log,
            )

    assert {audit["state_schema"] for audit in audits} == {test_case.expected_state_schema}
