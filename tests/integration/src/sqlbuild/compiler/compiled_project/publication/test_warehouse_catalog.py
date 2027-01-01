"""Real adapter catalog inspection and automatic standalone location synchronization."""

import hashlib
import json
import os
import sqlite3
import subprocess
import sys
from collections import Counter
from contextlib import closing
from pathlib import Path
from typing import Any

import duckdb
import pytest
from testcontainers.postgres import PostgresContainer

from scripts.native_tests.constants import POSTGRES_IMAGE
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CatalogBoundaryTestCase,
    CatalogInspectionTestCase,
    CatalogOldNameViewTestCase,
    CatalogWorkRelationTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.catalog.helpers import (
    wait_for_catalog,
    wait_for_mirrored_relations,
    wait_for_statistics,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    location_process,
    open_legacy_warehouse,
    snapshot_api,
    wait_for_generation,
    warehouse_history_page,
    warehouse_history_pages,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogInspectionTestCase("DuckDB catalog", "duckdb", "database", "BASE TABLE", "VIEW"),
        CatalogInspectionTestCase("SQLite catalog", "sqlite", "path", "BASE TABLE", "VIEW"),
    ],
    ids=lambda case: case.description,
)
def test_given_real_catalog_when_reading_pages_then_columns_and_physical_types_are_read_without_mutation(
    test_case: CatalogInspectionTestCase, tmp_path: Path
) -> None:
    fixture: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/warehouse_catalog.json").read_text()
    )
    project: Path = tmp_path / "project"
    adapter: Any
    connection: Any
    adapter, connection = open_legacy_warehouse(
        project, test_case.adapter_name, test_case.connection_key
    )
    _ = adapter.execute(connection=connection, sql=fixture["create_sql"])
    for index in range(fixture["extra_relations"]):
        _ = adapter.execute(
            connection=connection, sql=f"CREATE TABLE catalog_orders_{index:03} (amount INTEGER)"
        )
    adapter.close(connection)
    before: str = hashlib.sha256((project / "warehouse.db").read_bytes()).hexdigest()
    pages: list[dict[str, Any]] = warehouse_history_pages(project, "catalog", limit=100)
    assert tuple(len(page["records"]) for page in pages) == (100, 7)
    records: list[dict[str, Any]] = []
    for page in pages:
        records.extend(page["records"])
    assert [record["name"] for record in records] == sorted(record["name"] for record in records)
    by_name: dict[str, Any] = {record["name"]: record for record in records}
    expected: dict[str, Any] = fixture["record"] | {"relation_type": test_case.expected_table_type}
    assert by_name[expected["name"]] == expected
    assert by_name[expected["name"]]["relation_type"] == test_case.expected_table_type
    assert hashlib.sha256((project / "warehouse.db").read_bytes()).hexdigest() == before
    assert not (project / ".sqlbuild/control.sqlite3").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogWorkRelationTestCase(
            "SQLite catalog",
            "sqlite",
            "path",
            "Warehouse catalog skipped main.open_shipments: no readable columns",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_work_relations_lookalikes_and_an_unreadable_view_when_reading_catalog_then_only_their_columns_are_left_unread(
    test_case: CatalogWorkRelationTestCase, tmp_path: Path
) -> None:
    fixture: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/warehouse_catalog.json").read_text()
    )
    project: Path = tmp_path / "project"
    adapter: Any
    connection: Any
    adapter, connection = open_legacy_warehouse(
        project, test_case.adapter_name, test_case.connection_key
    )
    for statement in [
        fixture["create_sql"],
        *fixture["work_relation_sql"],
        *fixture["lookalike_sql"],
        *fixture["unreadable_view_sql"],
    ]:
        _ = adapter.execute(connection=connection, sql=statement)
    adapter.close(connection)
    page: dict[str, Any] = warehouse_history_page(project, "catalog")
    assert "failed" not in page, page
    records: dict[str, dict[str, Any]] = {record["name"]: record for record in page["records"]}
    assert fixture["record"]["name"] in records
    # Each relation's (columns read, work relation): every unread one is named here.
    expected: dict[str, tuple[bool, bool]] = {
        **dict.fromkeys(["orders", *fixture["lookalikes"]], (True, False)),
        **dict.fromkeys(fixture["work_relations"], (False, True)),
        fixture["unreadable_view"]: (False, False),
    }
    assert {
        name: (records[name]["columns"] is not None, records[name].get("work_relation", False))
        for name in expected
    } == expected
    assert (
        sum(record["columns"] is None for record in records.values())
        == len(fixture["work_relations"]) + 1
    )
    assert page["work_relations"] == fixture["work_relations"]
    assert page["skipped_relations"] == [fixture["unreadable_view"]]
    assert test_case.expected_skipped_warning.endswith(
        f".{page['skipped_relations'][0]}: no readable columns"
    )
    connection = adapter.connect({test_case.connection_key: str(project / "warehouse.db")})
    for statement in fixture["repair_view_sql"]:
        _ = adapter.execute(connection=connection, sql=statement)
    adapter.close(connection)
    repaired: dict[str, Any] = warehouse_history_page(project, "catalog")
    assert "skipped_relations" not in repaired
    assert "open_shipments" in {record["name"] for record in repaired["records"]}


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogWorkRelationTestCase(
            "SQLite catalog",
            "sqlite",
            "path",
            "Warehouse catalog skipped main.open_shipments: no readable columns",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_served_location_when_a_view_turns_unreadable_then_its_row_stays_and_dropped_relations_leave(
    test_case: CatalogWorkRelationTestCase, tmp_path: Path
) -> None:
    fixture: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/warehouse_catalog.json").read_text()
    )
    project: Path = tmp_path / "project"
    adapter: Any
    connection: Any
    adapter, connection = open_legacy_warehouse(
        project, test_case.adapter_name, test_case.connection_key
    )
    view_sql: list[str] = fixture["unreadable_view_sql"]
    for statement in [fixture["create_sql"], *view_sql[:-1]]:
        _ = adapter.execute(connection=connection, sql=statement)
    adapter.close(connection)
    (project / "orchestration/calendars/unexpected_calendar.py").unlink()
    write_files(project_dir=project, files={"sql/models/orders.sql": fixture["model"]})
    orders: dict[str, Any] = fixture["record"] | {"relation_type": "BASE TABLE"}
    view_name: str = fixture["unreadable_view"]
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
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
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        view: dict[str, Any] = {
            "state_database": None,
            "state_schema": "main",
            "name": view_name,
            "relation_type": "VIEW",
            "columns": [{"name": "shipment_id", "data_type": "INTEGER"}],
        }
        wait_for_mirrored_relations(
            control, {orders["name"]: orders, view_name: view}, location, log
        )
        connection = adapter.connect({test_case.connection_key: str(project / "warehouse.db")})
        for statement in [view_sql[-1], fixture["drop_table_sql"]]:
            _ = adapter.execute(connection=connection, sql=statement)
        adapter.close(connection)
        wait_for_mirrored_relations(control, {orders["name"]: None, view_name: view}, location, log)
        assert test_case.expected_skipped_warning in log.read_text()
        assert "Warehouse metadata read (catalog) failed" not in log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogOldNameViewTestCase(
            description="a view replaced by hand at an old name is no longer ours; an untouched one is",
            fixture="benchmarks/duckshop/edge_cases/orchestration/changed_old_name_view.json",
            expected_still_ours={"revenue": True, "refunds": False},
        )
    ],
    ids=lambda case: case.description,
)
def test_given_moved_models_when_a_location_syncs_the_catalog_then_each_old_name_view_records_whether_it_is_still_ours(
    test_case: CatalogOldNameViewTestCase, tmp_path: Path
) -> None:
    fixture: dict[str, Any] = json.loads(Path(test_case.fixture).read_text())
    project: Path = tmp_path / "project"
    executable: str = str(Path(sys.executable).with_name("sqb"))
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.db"\n'
                '[targets.development]\nschema = "main"\n'
            ),
            **{f"sql/models/{name}.sql": sql for name, sql in fixture["origin_models"].items()},
        },
    )
    for models in ("origin_models", "moved_models"):
        for stale in (project / "sql/models").glob("*.sql"):
            stale.unlink()
        write_files(
            project_dir=project,
            files={f"sql/models/{name}.sql": sql for name, sql in fixture[models].items()},
        )
        built: subprocess.CompletedProcess[str] = subprocess.run(
            [executable, "--project-dir", str(project), "build", "--target", "development"],
            capture_output=True,
            text=True,
            check=False,
        )
        assert built.returncode == 0, built.stdout + built.stderr
    with duckdb.connect(str(project / "warehouse.db")) as warehouse:
        _ = warehouse.execute(fixture["replace_sql"])
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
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
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        wait_for_mirrored_relations(
            control,
            {
                name: {
                    "state_database": None,
                    "state_schema": "main",
                    "name": name,
                    "relation_type": "VIEW",
                    "columns": [{"name": "amount", "data_type": "INTEGER"}],
                    "still_ours": still_ours,
                }
                for name, still_ours in test_case.expected_still_ours.items()
            },
            location,
            log,
        )


@pytest.mark.parametrize(
    "test_case",
    [CatalogBoundaryTestCase("Case-distinct physical identities", True)],
    ids=lambda case: case.description,
)
def test_given_case_distinct_postgres_relations_when_reading_catalog_then_columns_remain_exact(
    test_case: CatalogBoundaryTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/warehouse_catalog.json").read_text()
    )
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "postgres"\n'
                '[connections.local]\nconninfo = "${ENV:SQLBUILD_CATALOG_TEST_URL}"\n'
                '[targets.development]\nschema = "main"\n'
            ),
            "orchestration/calendars/unexpected_calendar.py": (
                "from sqlbuild.orchestration import calendar\n"
                'raise AssertionError("unexpected declaration import")\n'
                "@calendar(name='unexpected_calendar', description='Never imported.', horizon='1d')\n"
                "def unexpected(window):\n    return []\n"
            ),
        },
    )
    with PostgresContainer(POSTGRES_IMAGE, driver=None) as postgres:
        url: str = postgres.get_connection_url()
        monkeypatch.setenv("SQLBUILD_CATALOG_TEST_URL", url)
        adapter: PostgresAdapter = PostgresAdapter()
        connection: Any = adapter.connect({"conninfo": url})
        for sql in fixture["postgres_sql"]:
            _ = adapter.execute(connection=connection, sql=sql)
        adapter.close(connection)
        page: Any = warehouse_history_page(project, "catalog")
        assert ("failed" not in page) is test_case.expected_page_delivered
        assert page == {"records": fixture["postgres_records"], "next_after": None}


@pytest.mark.parametrize(
    "test_case",
    [CatalogBoundaryTestCase("Non-authoritative schema-only namespace", False)],
    ids=lambda case: case.description,
)
def test_given_non_authoritative_adapter_scope_when_reading_catalog_then_no_page_can_authorize_removal(
    test_case: CatalogBoundaryTestCase,
    tmp_path: Path,
) -> None:
    fixture: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/warehouse_catalog.json").read_text()
    )
    project: Path = tmp_path / "project"
    adapter: Any
    connection: Any
    adapter, connection = open_legacy_warehouse(project, "sqlite", "path")
    adapter.close(connection)
    # Exercise Databricks' real schema-only capability with a local read-only connection.
    result: subprocess.CompletedProcess[str] = subprocess.run(
        [
            sys.executable,
            "-c",
            "from pathlib import Path\n"
            "import sys\n"
            "from sqlbuild._native import run_location_command\n"
            "from sqlbuild.adapters.sqlite.classes.sqlite_adapter import SqliteAdapter\n"
            "from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter\n"
            "SqliteAdapter.lists_relations_authoritatively = DatabricksAdapter.lists_relations_authoritatively\n"
            "raise SystemExit(run_location_command(project_dir=Path(sys.argv[1]), "
            "location_id='00000000-0000-0000-0000-000000000001', selected_target='development', "
            "generation=1, server_url='http://127.0.0.1:1', action='runtime'))\n",
            str(project),
        ],
        input=json.dumps(
            {
                "catalog": {
                    "location": {
                        "database": fixture["non_authoritative_database"],
                        "schema": "main",
                    }
                }
            }
        )
        + "\n",
        text=True,
        capture_output=True,
        timeout=20,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    assert ("failed" not in json.loads(result.stdout)) is test_case.expected_page_delivered
    assert (
        "Warehouse metadata read (catalog) failed: ValueError: catalog listing is not "
        "authoritative for this namespace; scan incomplete. No page delivered."
    ) in result.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogInspectionTestCase(
            "DuckDB automatic catalog", "duckdb", "database", "BASE TABLE", "VIEW", 0
        ),
        CatalogInspectionTestCase(
            "SQLite automatic catalog", "sqlite", "path", "BASE TABLE", "VIEW"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_served_location_when_catalog_changes_then_facts_and_current_projection_follow_the_warehouse(
    test_case: CatalogInspectionTestCase, tmp_path: Path
) -> None:
    fixture: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/warehouse_catalog.json").read_text()
    )
    project: Path = tmp_path / "project"
    adapter: Any
    connection: Any
    adapter, connection = open_legacy_warehouse(
        project, test_case.adapter_name, test_case.connection_key
    )
    _ = adapter.execute(connection=connection, sql=fixture["create_sql"])
    adapter.close(connection)
    (project / "orchestration/calendars/unexpected_calendar.py").unlink()
    write_files(project_dir=project, files={"sql/models/orders.sql": fixture["model"]})
    expected: dict[str, Any] = fixture["record"] | {"relation_type": test_case.expected_table_type}
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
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
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        wait_for_catalog(control, [expected], location, log)
        samples: list[dict[str, Any]] = wait_for_statistics(
            control, expected["name"], location, log
        )
        assert len(samples) == 1
        assert samples[0]["name"] == expected["name"]
        assert samples[0]["byte_count"] is None
        assert samples[0]["byte_count_basis"] is None
        assert samples[0]["row_count"] == test_case.expected_metadata_rows
        connection = adapter.connect({test_case.connection_key: str(project / "warehouse.db")})
        _ = adapter.execute(connection=connection, sql=fixture["alter_sql"])
        adapter.close(connection)
        expected = expected | {
            "columns": [*expected["columns"], {"name": "shipped", "data_type": "INTEGER"}]
        }
        wait_for_catalog(control, [expected], location, log)
        connection = adapter.connect({test_case.connection_key: str(project / "warehouse.db")})
        for statement in fixture["replace_sql"]:
            _ = adapter.execute(connection=connection, sql=statement)
        adapter.close(connection)
        expected = expected | {
            "relation_type": test_case.expected_view_type,
            "columns": [{"name": "order_id", "data_type": "INTEGER"}],
        }
        wait_for_catalog(control, [expected], location, log)
        connection = adapter.connect({test_case.connection_key: str(project / "warehouse.db")})
        _ = adapter.execute(connection=connection, sql=fixture["drop_sql"])
        adapter.close(connection)
        wait_for_catalog(control, [], location, log)
        connection = adapter.connect({test_case.connection_key: str(project / "warehouse.db")})
        _ = adapter.execute(connection=connection, sql=fixture["create_sql"])
        adapter.close(connection)
        expected = fixture["record"] | {"relation_type": test_case.expected_table_type}
        wait_for_catalog(control, [expected], location, log)
        with closing(sqlite3.connect(control)) as database:
            _ = database.execute("DELETE FROM sqb_warehouse_catalog")
            database.commit()
        wait_for_catalog(control, [expected], location, log)
        current: list[dict[str, Any]] = wait_for_statistics(
            control, expected["name"], location, log
        )
        assert samples[0] in current
        assert (
            Counter(record["observed_at"][:13] for record in current)[
                samples[0]["observed_at"][:13]
            ]
            == 1
        )
