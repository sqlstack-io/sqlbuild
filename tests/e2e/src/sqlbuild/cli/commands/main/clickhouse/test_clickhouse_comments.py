"""Real-warehouse e2e: a ClickHouse build writes descriptions as comments and follows an edit."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    build_succeeds,
    commented_incremental_sql,
    comments_project,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseMarkerUpgradeE2ETestCase,
    ClickHouseWarehouseCommentsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    clickhouse_relation_comments,
    create_clickhouse_schema,
    described_microbatch_project_files,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
    rewind_orders_to_marker_release,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseWarehouseCommentsE2ETestCase(
            description="a seed, view, table and kept incremental, then edits that rebuild a table and drop a column comment",
            edited_description="Orders, appended.",
            expected_created={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders as a table.",
                "orders_incremental": "Orders kept incrementally.",
                "orders_incremental.id": "Incremental id.",
                "orders_incremental.amount": "Amount in cents.",
            },
            expected_edited={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders, rebuilt.",
                "orders_incremental": "Orders, appended.",
                "orders_incremental.amount": "Amount in cents.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_clickhouse_models_when_descriptions_change_then_comments_follow(
    test_case: ClickHouseWarehouseCommentsE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_comments")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)
    project_dir: Path = comments_project(
        tmp_path,
        "",
        build_clickhouse_project_toml(
            project_name="comments_project", schema_name=schema_name, config=clickhouse_e2e_config
        ),
    )
    try:
        build_succeeds(project_dir)
        created: dict[str, object] = clickhouse_relation_comments(
            config=clickhouse_e2e_config, schema_name=schema_name
        )
        (project_dir / "sql/models/orders_incremental.sql").write_text(
            commented_incremental_sql(test_case.edited_description, "")
        )
        (project_dir / "sql/models/orders_table.sql").write_text(
            'MODEL (description "Orders, rebuilt.", materialized table);\n\n'
            'SELECT id, amount FROM __seed("orders_raw")\n'
        )
        build_succeeds(project_dir)

        assert created == test_case.expected_created
        assert (
            clickhouse_relation_comments(config=clickhouse_e2e_config, schema_name=schema_name)
            == test_case.expected_edited
        )
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseMarkerUpgradeE2ETestCase(
            description="marker comment history resumes and the description replaces the marker",
            expected_partition_counts=(("2026-01-01T00:00:00", 1), ("2026-01-01T01:00:00", 1)),
            expected_comments={"orders": "Test model.", "orders.id": "Order id."},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_marker_release_microbatch_when_rebuilding_then_no_batch_is_recomputed(
    test_case: ClickHouseMarkerUpgradeE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_marker")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="microbatch_comments",
        repo_files=described_microbatch_project_files(
            schema_name=schema_name, config=clickhouse_e2e_config
        ),
    )
    try:
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"CREATE TABLE {schema_name}.raw_events (id Int64, event_time DateTime, "
                "payload String) ENGINE = MergeTree ORDER BY id",
                f"INSERT INTO {schema_name}.raw_events VALUES (1, '2026-01-01 00:30:00', 'a'), "
                "(2, '2026-01-01 01:30:00', 'b'), (3, '2026-01-01 02:30:00', 'c'), "
                "(4, '2026-01-01 03:30:00', 'd')",
            ),
        )
        build_succeeds(project_dir)
        generation: str = rewind_orders_to_marker_release(
            config=clickhouse_e2e_config, schema_name=schema_name
        )

        build_succeeds(project_dir)

        assert (
            fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql=(
                    f"SELECT partition_start, count() FROM {schema_name}._sqlbuild_microbatches "
                    "WHERE record_type = 'partition_completion' AND partition_start IN "
                    "('2026-01-01T00:00:00', '2026-01-01T01:00:00') "
                    "GROUP BY partition_start ORDER BY partition_start"
                ),
            )
            == test_case.expected_partition_counts
        )
        assert fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT DISTINCT physical_generation_id FROM {schema_name}._sqlbuild_microbatches",
        ) == ((generation,),)
        assert (
            clickhouse_relation_comments(config=clickhouse_e2e_config, schema_name=schema_name)
            == test_case.expected_comments
        )
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)
