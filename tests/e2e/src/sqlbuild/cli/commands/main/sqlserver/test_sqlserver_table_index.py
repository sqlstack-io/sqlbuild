from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerColumnstoreRefusalE2ETestCase,
    SqlServerMigratedIndexE2ETestCase,
    SqlServerSnapshotIndexChangeE2ETestCase,
    SqlServerTableIndexE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_sqlserver_table_index_project_files,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_model_rows,
    fetch_sqlserver_table_indexes,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    plan_warning_codes,
    prepare_inline_project,
    run_sqb,
)

_XML_MODEL_SQL: str = "SELECT 1 AS order_id, CAST('<order/>' AS XML) AS payload\n"


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerTableIndexE2ETestCase(
            description="each index setting builds and reruns every table materialization",
            rerun_sql=(
                "UPDATE {orders} SET amount = 15.00, updated_at = '2026-01-02' "
                "WHERE order_id = 1; "
                "INSERT INTO {orders} VALUES (3, 30.00, '2026-01-02')"
            ),
            expected_indexes=(
                ("append_clustered", "CLUSTERED"),
                ("append_default", "CLUSTERED COLUMNSTORE"),
                ("append_heap", "HEAP"),
                ("merge_clustered", "CLUSTERED"),
                ("merge_default", "CLUSTERED COLUMNSTORE"),
                ("merge_heap", "HEAP"),
                ("snapshot_clustered", "CLUSTERED"),
                ("snapshot_default", "CLUSTERED COLUMNSTORE"),
                ("snapshot_heap", "HEAP"),
                ("table_clustered", "CLUSTERED"),
                ("table_default", "CLUSTERED COLUMNSTORE"),
                ("table_heap", "HEAP"),
            ),
            expected_rows_after_rerun=(
                ("append_clustered", 5, "95.00"),
                ("append_default", 5, "95.00"),
                ("append_heap", 5, "95.00"),
                ("merge_clustered", 3, "65.00"),
                ("merge_default", 3, "65.00"),
                ("merge_heap", 3, "65.00"),
                ("snapshot_clustered", 4, "75.00"),
                ("snapshot_default", 4, "75.00"),
                ("snapshot_heap", 4, "75.00"),
                ("table_clustered", 3, "65.00"),
                ("table_default", 3, "65.00"),
                ("table_heap", 3, "65.00"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_index_settings_when_building_on_sqlserver_then_tables_get_their_index(
    tmp_path: Path,
    test_case: SqlServerTableIndexE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_index")
    orders: str = relation_name(schema_name=schema_name, name="raw_orders")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_table_index",
        repo_files=build_sqlserver_table_index_project_files(
            project_toml=build_sqlserver_project_toml(
                project_name="sqlserver_table_index", schema_name=schema_name, config=config
            ),
            schema_name=schema_name,
        ),
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    execute_sqlserver_sql(
        sql=f"CREATE TABLE {orders} (order_id INT, amount DECIMAL(10, 2), updated_at DATETIME2); "
        f"INSERT INTO {orders} VALUES (1, 10.00, '2026-01-01'), (2, 20.00, '2026-01-01')",
        config=config,
    )

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--concurrency", "4"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        assert (
            fetch_sqlserver_table_indexes(schema_name=schema_name, config=config)
            == test_case.expected_indexes
        )

        execute_sqlserver_sql(sql=test_case.rerun_sql.format(orders=orders), config=config)
        rerun: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--concurrency", "4"), project_dir=project_dir
        )

        assert rerun.returncode == 0, rerun.stdout + rerun.stderr
        assert (
            fetch_sqlserver_table_indexes(schema_name=schema_name, config=config)
            == test_case.expected_indexes
        )
        assert (
            fetch_sqlserver_model_rows(
                schema_name=schema_name,
                names=tuple(name for name, _ in test_case.expected_indexes),
                config=config,
            )
            == test_case.expected_rows_after_rerun
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerColumnstoreRefusalE2ETestCase(
            description="an xml column refuses columnstore and leaves no table; the connection picks heap",
            expected_failure_fragments=(
                "A720",
                "cannot participate in a columnstore index",
                "sqlserver (index 'heap')",
            ),
            expected_index_after_heap=(("xml_orders", "HEAP"),),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_columnstore_refusal_when_building_on_sqlserver_then_connection_heap_recovers(
    tmp_path: Path,
    test_case: SqlServerColumnstoreRefusalE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_refusal")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_columnstore_refusal",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="sqlserver_columnstore_refusal",
                schema_name=schema_name,
                config=config,
            ),
            "sql/models/xml_orders.sql": (
                "MODEL (description 'Orders with an xml payload.', materialized table);\n\n"
                + _XML_MODEL_SQL
            ),
        },
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)

    try:
        refused: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert refused.returncode == 1, refused.stdout + refused.stderr
        for fragment in test_case.expected_failure_fragments:
            assert fragment in refused.stdout + refused.stderr
        assert fetch_sqlserver_table_indexes(schema_name=schema_name, config=config) == ()

        project_toml: Path = project_dir / "sqlbuild_project.toml"
        project_toml.write_text(
            project_toml.read_text(encoding="utf-8").replace(
                "\n[targets.dev]", 'table_index = "heap"\n\n[targets.dev]'
            ),
            encoding="utf-8",
        )
        heap: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert heap.returncode == 0, heap.stdout + heap.stderr
        assert (
            fetch_sqlserver_table_indexes(schema_name=schema_name, config=config)
            == test_case.expected_index_after_heap
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerMigratedIndexE2ETestCase(
            description="a migrated incremental table keeps its index",
            expected_indexes=(
                ("moved_clustered", "CLUSTERED"),
                ("moved_default", "CLUSTERED COLUMNSTORE"),
                ("moved_heap", "HEAP"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_indexed_incremental_when_migrating_on_sqlserver_then_index_is_kept(
    tmp_path: Path,
    test_case: SqlServerMigratedIndexE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_migindex")
    orders: str = relation_name(schema_name=schema_name, name="raw_orders")
    files: dict[str, str] = build_sqlserver_table_index_project_files(
        project_toml=build_sqlserver_project_toml(
            project_name="sqlserver_migrated_index", schema_name=schema_name, config=config
        ),
        schema_name=schema_name,
        kinds=("merge",),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="sqlserver_migrated_index", repo_files=files
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    execute_sqlserver_sql(
        sql=f"CREATE TABLE {orders} (order_id INT, amount DECIMAL(10, 2), updated_at DATETIME2); "
        f"INSERT INTO {orders} VALUES (1, 10.00, '2026-01-01'), (2, 20.00, '2026-01-01')",
        config=config,
    )

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for model in sorted((project_dir / "sql" / "models").glob("merge_*.sql")):
            moved: Path = model.with_name(model.name.replace("merge_", "moved_"))
            moved.write_text(
                model.read_text(encoding="utf-8").replace(
                    "materialized incremental,",
                    f"materialized incremental,\n  migrate_from {model.stem},",
                ),
                encoding="utf-8",
            )
            model.unlink()

        migrated: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert migrated.returncode == 0, migrated.stdout + migrated.stderr
        assert (
            fetch_sqlserver_table_indexes(
                schema_name=schema_name, config=config, name_like="moved[_]%"
            )
            == test_case.expected_indexes
        )
        assert fetch_sqlserver_model_rows(
            schema_name=schema_name,
            names=tuple(name for name, _ in test_case.expected_indexes),
            config=config,
        ) == tuple((name, 2, "30.00") for name, _ in test_case.expected_indexes)
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerSnapshotIndexChangeE2ETestCase(
            description="a changed snapshot index warns unless a full refresh rebuilds it",
            expected_plan_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_full_refresh_codes=("TABLE_LAYOUT_BLOCKS",),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_changed_snapshot_index_when_planning_on_sqlserver_then_full_refresh_does_not_warn(
    tmp_path: Path,
    test_case: SqlServerSnapshotIndexChangeE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_snapindex")
    orders: str = relation_name(schema_name=schema_name, name="raw_orders")
    files: dict[str, str] = build_sqlserver_table_index_project_files(
        project_toml=build_sqlserver_project_toml(
            project_name="sqlserver_snapshot_index", schema_name=schema_name, config=config
        ),
        schema_name=schema_name,
        kinds=("snapshot",),
        suffixes=("default",),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="sqlserver_snapshot_index", repo_files=files
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    execute_sqlserver_sql(
        sql=f"CREATE TABLE {orders} (order_id INT, amount DECIMAL(10, 2), updated_at DATETIME2); "
        f"INSERT INTO {orders} VALUES (1, 10.00, '2026-01-01')",
        config=config,
    )

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        model: Path = project_dir / "sql" / "models" / "snapshot_default.sql"
        model.write_text(
            model.read_text(encoding="utf-8").replace(
                "updated_at updated_at\n);",
                "updated_at updated_at,\n  sqlserver (index 'heap')\n);",
            ),
            encoding="utf-8",
        )

        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )
        full_refresh_plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json", "--full-refresh"), project_dir=project_dir
        )
        assert (plan.returncode, full_refresh_plan.returncode) == (0, 0), (
            plan.stderr + full_refresh_plan.stderr
        )
        assert plan_warning_codes(plan.stdout) == test_case.expected_plan_codes
        assert plan_warning_codes(full_refresh_plan.stdout) == test_case.expected_full_refresh_codes
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
