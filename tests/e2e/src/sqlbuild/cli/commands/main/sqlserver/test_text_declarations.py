"""SQL Server E2E coverage: bare VARCHAR, STRING and TEXT declarations store as NVARCHAR(MAX)."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerBareTextModelE2ETestCase,
    SqlServerBareTextSeedE2ETestCase,
    SqlServerDeclaredLengthE2ETestCase,
    SqlServerDeclaredSeedE2ETestCase,
    SqlServerIgnoredMicrobatchTextE2ETestCase,
    SqlServerRecodedTextE2ETestCase,
    SqlServerSourceTextE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
    plan_schema_findings,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_SEED_YAML: str = (
    "seeds:\n  - name: rates\n    description: Tiers.\n    columns:\n"
    "      - {{name: id, type: INTEGER}}\n      - {{name: tier, type: {column_type}}}\n"
)
_MODEL: str = (
    "MODEL (description 'Tiers.', {config},\n  columns (tier (type {column_type})));\n\n"
    "{select_sql}\n"
)
_INCREMENTAL: str = "materialized incremental,\n  incremental_strategy append"
_DECLARED_TABLE: str = (
    "MODEL (description 'Tiers.', materialized table,\n  columns (tier (type {column_type})));\n\n"
    "SELECT CAST(N'{tier}' AS {source_type}) AS tier\n"
)
_ALTERED: str = "would cut or change"
_COLUMN_TYPE_SQL: str = (
    "SELECT TYPE_NAME(c.user_type_id), c.max_length FROM sys.columns AS c "
    "WHERE c.object_id = OBJECT_ID(N'{relation}') AND c.name = N'tier'"
)

_SOURCE_YAML: str = (
    "sources:\n  - name: raw_tiers\n    description: Tiers.\n"
    "    schema: {schema_name}\n    table: raw_tiers\n    type_enforcement: true\n"
    "    columns:\n      - {{name: id, type: INTEGER}}\n      - {{name: tier, type: {declared_type}}}\n"
)
_SOURCE_MODEL: str = (
    "MODEL (description 'Tiers.', materialized table);\n\n"
    'SELECT id, tier FROM __source("raw_tiers")\n'
)
_SOURCE_ALTERED: str = "sqlbuild: source column [tier] holds text that {declared_type} " + _ALTERED


_MICROBATCH: str = (
    "MODEL (description 'Tiers.',\n  materialized incremental,\n"
    "  incremental_strategy delete_insert,\n  incremental_mode microbatch,\n"
    "  microbatch_strategy watermark,\n  cursor_watermark_mode all,\n  cursor loaded_at,\n"
    "  cursor_type timestamp,\n  cursor_grain hour,\n  batch_size 1h,\n"
    "  cursor_inputs (raw_tiers (column loaded_at, roles [filter, watermark])),\n"
    "  columns (tier (type {column_type})));\n\n"
    'SELECT id, loaded_at, tier FROM __source("raw_tiers")\n'
    "WHERE loaded_at >= __cursor_start() AND loaded_at < __cursor_end()\n"
)
_IGNORING_MICROBATCH: str = (
    "MODEL (description 'Tiers.',\n  materialized incremental,\n"
    "  incremental_strategy delete_insert,\n  incremental_mode microbatch,\n"
    "  microbatch_strategy watermark,\n  cursor_watermark_mode all,\n  cursor loaded_at,\n"
    "  cursor_type timestamp,\n  cursor_grain hour,\n  batch_size 1h,\n"
    "  on_schema_change ignore,\n"
    "  cursor_inputs (raw_tiers (column loaded_at, roles [filter, watermark])));\n\n"
    'SELECT id, loaded_at, tier FROM __source("raw_tiers")\n'
    "WHERE loaded_at >= __cursor_start() AND loaded_at < __cursor_end()\n"
)
_RECODED_SELECT: str = 'SELECT id, loaded_at, tier FROM __source("raw_tiers")\n'
_RECODED_APPEND: str = (
    "MODEL (description 'Tiers.', materialized incremental,\n  incremental_strategy append);\n\n"
    + _RECODED_SELECT
)
_RECODED_MERGE: str = (
    "MODEL (description 'Tiers.', materialized incremental,\n  incremental_strategy merge,\n"
    "  unique_key [id]);\n\n" + _RECODED_SELECT
)
_RECODED_MICROBATCH: str = (
    "MODEL (description 'Tiers.',\n  materialized incremental,\n"
    "  incremental_strategy delete_insert,\n  incremental_mode microbatch,\n"
    "  microbatch_strategy watermark,\n  cursor_watermark_mode all,\n  cursor loaded_at,\n"
    "  cursor_type timestamp,\n  cursor_grain hour,\n  batch_size 1h,\n"
    "  cursor_inputs (raw_tiers (column loaded_at, roles [filter, watermark])));\n\n"
    + _RECODED_SELECT
    + "WHERE loaded_at >= __cursor_start() AND loaded_at < __cursor_end()\n"
)
_RECODED_SNAPSHOT: str = (
    "MODEL (description 'Tiers.', materialized snapshot,\n"
    "  unique_key [id], snapshot_strategy check, check_columns [tier]);\n\n" + _RECODED_SELECT
)
_RECODED_FRAGMENT: str = f"varchar(30) {_ALTERED}, such as 'Ωmega'"


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerBareTextSeedE2ETestCase(
            description="a bare VARCHAR seed column loads Gold, fresh and changed",
            column_type="VARCHAR",
            expected_type=("nvarchar", -1),
            expected_rows=((1, "Gold"), (2, "Platinum")),
        ),
        SqlServerBareTextSeedE2ETestCase(
            description="a STRING seed column loads Gold, fresh and changed",
            column_type="STRING",
            expected_type=("nvarchar", -1),
            expected_rows=((1, "Gold"), (2, "Platinum")),
        ),
        SqlServerBareTextSeedE2ETestCase(
            description="a TEXT seed column stores NVARCHAR(MAX), not legacy text",
            column_type="TEXT",
            expected_type=("nvarchar", -1),
            expected_rows=((1, "Gold"), (2, "Platinum")),
        ),
        SqlServerBareTextSeedE2ETestCase(
            description="a sized VARCHAR(8) seed column keeps its width",
            column_type="VARCHAR(8)",
            expected_type=("varchar", 8),
            expected_rows=((1, "Gold"), (2, "Platinum")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bare_text_seed_column_when_loading_on_sqlserver_then_it_stores_nvarchar_max(
    test_case: SqlServerBareTextSeedE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_seed")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_seed",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_seed", schema_name=schema_name, config=config
                ),
                "sql/seeds/rates.csv": "id,tier\n1,Gold\n",
                "sql/seeds/rates.yml": _SEED_YAML.format(column_type=test_case.column_type),
            },
        )
        fresh: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        (project_dir / "sql/seeds/rates.csv").write_text("id,tier\n1,Gold\n2,Platinum\n")
        changed: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        relation: str = relation_name(schema_name=schema_name, name="rates")
        assert (fresh.returncode, changed.returncode) == (0, 0), (
            fresh.stdout + fresh.stderr + changed.stdout + changed.stderr
        )
        assert fetch_sqlserver_rows(
            sql=_COLUMN_TYPE_SQL.format(relation=relation), config=config
        ) == (test_case.expected_type,)
        assert (
            fetch_sqlserver_rows(sql=f"SELECT id, tier FROM {relation} ORDER BY id", config=config)
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerDeclaredSeedE2ETestCase(
            description="a declared VARCHAR(5) seed column loads text that fits",
            csv="id,tier\n1,Gold\n",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=((1, "Gold"),),
        ),
        SqlServerDeclaredSeedE2ETestCase(
            description="a declared VARCHAR(5) seed column fails on national text it would change",
            csv="id,tier\n1,Gold\n2,Ωmega\n",
            expected_return_code=1,
            expected_fragment=f"VARCHAR(5) {_ALTERED}, such as 'Ωmega'",
            expected_rows=(),
        ),
        SqlServerDeclaredSeedE2ETestCase(
            description="a declared VARCHAR(5) seed column fails on text whose overflow is spaces",
            csv='id,tier\n1,"Gold   "\n',
            expected_return_code=1,
            expected_fragment=f"VARCHAR(5) {_ALTERED}, such as 'Gold   '",
            expected_rows=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_declared_text_seed_column_when_loading_on_sqlserver_then_text_never_changes_silently(
    test_case: SqlServerDeclaredSeedE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_seed_length")
    relation: str = relation_name(schema_name=schema_name, name="rates")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_seed_length",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_seed_length", schema_name=schema_name, config=config
                ),
                "sql/seeds/rates.csv": test_case.csv,
                "sql/seeds/rates.yml": _SEED_YAML.format(column_type="VARCHAR(5)"),
            },
        )

        build: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = build.stdout + build.stderr
        assert build.returncode == test_case.expected_return_code, output
        assert test_case.expected_fragment in output, output
        assert (
            fetch_sqlserver_rows(
                sql=f"IF OBJECT_ID(N'{relation}') IS NULL SELECT 0 AS id, N'' AS tier WHERE 1 = 0 "
                f"ELSE SELECT id, tier FROM {relation} ORDER BY id",
                config=config,
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerBareTextModelE2ETestCase(
            description="a bare VARCHAR column given an integer stores NVARCHAR(MAX)",
            config="materialized table",
            column_type="VARCHAR",
            select_sql="SELECT 1234 AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("1234",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a bare VARCHAR column given varchar(8) widens to NVARCHAR(MAX)",
            config="materialized table",
            column_type="VARCHAR",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a bare VARCHAR column given nvarchar(8) widens to NVARCHAR(MAX)",
            config="materialized table",
            column_type="VARCHAR",
            select_sql="SELECT CAST(N'Gold' AS NVARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an incremental bare VARCHAR column given nvarchar(8) stores NVARCHAR(MAX)",
            config=_INCREMENTAL,
            column_type="VARCHAR",
            select_sql="SELECT CAST(N'Gold' AS NVARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",), ("Gold",)),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a VARCHAR(MAX) column given varchar(8) stores VARCHAR(MAX)",
            config="materialized table",
            column_type="VARCHAR(MAX)",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("varchar", -1), ("varchar", -1)),
            expected_rows=(("Gold",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an incremental VARCHAR(MAX) column given varchar(8) stores VARCHAR(MAX)",
            config=_INCREMENTAL,
            column_type="VARCHAR(MAX)",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("varchar", -1), ("varchar", -1)),
            expected_rows=(("Gold",), ("Gold",)),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an incremental NVARCHAR(MAX) column given nvarchar(8) stores NVARCHAR(MAX)",
            config=_INCREMENTAL,
            column_type="NVARCHAR(MAX)",
            select_sql="SELECT CAST(N'Gold' AS NVARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",), ("Gold",)),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an incremental VARCHAR(8) column widened outside sqb reports its new length",
            config=_INCREMENTAL,
            column_type="VARCHAR(8)",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="ALTER TABLE {relation} ALTER COLUMN tier VARCHAR(30)",
            expected_types=(("varchar", 8), ("varchar", 30)),
            expected_rows=(("Gold",), ("Gold",)),
            expected_plan_findings=("column_type_changed",),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a length-less NVARCHAR column keeps text longer than 30 characters",
            config="materialized table",
            column_type="NVARCHAR",
            select_sql="SELECT CAST(N'Platinum tier for the longest members' AS NVARCHAR(MAX)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Platinum tier for the longest members",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a length-less CHAR column keeps the produced length",
            config="materialized table",
            column_type="CHAR",
            select_sql="SELECT CAST('Gold' AS CHAR(10)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("char", 10), ("char", 10)),
            expected_rows=(("Gold      ",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a length-less VARBINARY column keeps the produced length",
            config="materialized table",
            column_type="VARBINARY",
            select_sql="SELECT CAST(0x0102 AS VARBINARY(64)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("varbinary", 64), ("varbinary", 64)),
            expected_rows=((b"\x01\x02",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a STRING column given an integer stores NVARCHAR(MAX)",
            config="materialized table",
            column_type="STRING",
            select_sql="SELECT 1234 AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("1234",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a TEXT column given an integer stores NVARCHAR(MAX)",
            config="materialized table",
            column_type="TEXT",
            select_sql="SELECT 1234 AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("1234",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a sized VARCHAR(8) column keeps its width",
            config="materialized table",
            column_type="VARCHAR(8)",
            select_sql="SELECT 1234 AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("varchar", 8), ("varchar", 8)),
            expected_rows=(("1234",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an enforced contract's bare VARCHAR column stores NVARCHAR(MAX)",
            config="materialized table,\n  contract enforced",
            column_type="VARCHAR",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",),),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an incremental bare VARCHAR column stores and appends NVARCHAR(MAX)",
            config=_INCREMENTAL,
            column_type="VARCHAR",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",), ("Gold",)),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="an incremental table an earlier release stored as varchar keeps it",
            config=_INCREMENTAL,
            column_type="VARCHAR",
            select_sql="SELECT CAST('Gold' AS VARCHAR(8)) AS tier",
            stored_type_sql="ALTER TABLE {relation} ALTER COLUMN tier VARCHAR(30)",
            expected_types=(("nvarchar", -1), ("varchar", 30)),
            expected_rows=(("Gold",), ("Gold",)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bare_text_model_column_when_building_on_sqlserver_then_it_stores_nvarchar_max(
    test_case: SqlServerBareTextModelE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_model")
    relation: str = relation_name(schema_name=schema_name, name="tiers")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_model",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_model", schema_name=schema_name, config=config
                ),
                "sql/models/tiers.sql": _MODEL.format(
                    config=test_case.config,
                    column_type=test_case.column_type,
                    select_sql=test_case.select_sql,
                ),
            },
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        first_type: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
            sql=_COLUMN_TYPE_SQL.format(relation=relation), config=config
        )
        execute_sqlserver_sql(
            sql=test_case.stored_type_sql.format(relation=relation), config=config
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )

        assert (first.returncode, second.returncode, plan.returncode) == (
            0,
            test_case.expected_second_return_code,
            0,
        ), first.stdout + first.stderr + second.stdout + second.stderr + plan.stderr
        assert plan_schema_findings(plan_stdout=plan.stdout) == test_case.expected_plan_findings, (
            plan.stdout
        )
        assert (
            *first_type,
            *fetch_sqlserver_rows(sql=_COLUMN_TYPE_SQL.format(relation=relation), config=config),
        ) == test_case.expected_types
        assert (
            fetch_sqlserver_rows(sql=f"SELECT tier FROM {relation}", config=config)
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerBareTextModelE2ETestCase(
            description="a microbatch bare VARCHAR column over varchar appends on its second build",
            config="",
            column_type="VARCHAR",
            select_sql="",
            stored_type_sql="SELECT 1",
            expected_types=(("nvarchar", -1), ("nvarchar", -1)),
            expected_rows=(("Gold",), ("Silver",)),
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a microbatch column narrowed outside sqb fails on text that cannot fit",
            config="",
            column_type="VARCHAR",
            select_sql="",
            stored_type_sql="ALTER TABLE {relation} ALTER COLUMN tier VARCHAR(4)",
            expected_types=(("nvarchar", -1), ("varchar", 4)),
            expected_rows=(("Gold",),),
            expected_second_return_code=1,
        ),
        SqlServerBareTextModelE2ETestCase(
            description="a microbatch table an earlier release stored as varchar keeps it",
            config="",
            column_type="VARCHAR",
            select_sql="",
            stored_type_sql="ALTER TABLE {relation} ALTER COLUMN tier VARCHAR(30)",
            expected_types=(("nvarchar", -1), ("varchar", 30)),
            expected_rows=(("Gold",), ("Silver",)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bare_text_microbatch_column_when_building_twice_on_sqlserver_then_it_appends(
    test_case: SqlServerBareTextModelE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_batch")
    relation: str = relation_name(schema_name=schema_name, name="tiers")
    source: str = relation_name(schema_name=schema_name, name="raw_tiers")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        execute_sqlserver_sql(
            sql=(
                f"CREATE TABLE {source} (id INT, loaded_at DATETIME2, tier VARCHAR(8)); "
                f"INSERT INTO {source} VALUES (1, '2026-01-01T00:15:00', 'Gold')"
            ),
            config=config,
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_batch",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_batch", schema_name=schema_name, config=config
                ),
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_tiers\n    description: Tiers.\n"
                    f"    schema: {schema_name}\n    table: raw_tiers\n"
                ),
                "sql/models/tiers.sql": _MICROBATCH.format(column_type=test_case.column_type),
            },
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        first_type: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
            sql=_COLUMN_TYPE_SQL.format(relation=relation), config=config
        )
        execute_sqlserver_sql(
            sql=test_case.stored_type_sql.format(relation=relation)
            + f"; INSERT INTO {source} VALUES (2, '2026-01-01T02:15:00', 'Silver')",
            config=config,
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )

        assert (first.returncode, second.returncode, plan.returncode) == (
            0,
            test_case.expected_second_return_code,
            0,
        ), first.stdout + first.stderr + second.stdout + second.stderr + plan.stderr
        assert plan_schema_findings(plan_stdout=plan.stdout) == test_case.expected_plan_findings, (
            plan.stdout
        )
        assert (
            *first_type,
            *fetch_sqlserver_rows(sql=_COLUMN_TYPE_SQL.format(relation=relation), config=config),
        ) == test_case.expected_types
        assert (
            fetch_sqlserver_rows(sql=f"SELECT tier FROM {relation} ORDER BY id", config=config)
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) holds text that fits",
            column_type="VARCHAR(5)",
            source_type="VARCHAR(8)",
            tier="Gold",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",),),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) fails on longer text",
            column_type="VARCHAR(5)",
            source_type="VARCHAR(8)",
            tier="Platinum",
            expected_return_code=1,
            expected_fragment=f"VARCHAR(5) {_ALTERED}, such as 'Platinum'",
            expected_rows=(),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) fails on text whose only overflow is trailing spaces",
            column_type="VARCHAR(5)",
            source_type="VARCHAR(8)",
            tier="Gold   ",
            expected_return_code=1,
            expected_fragment=f"VARCHAR(5) {_ALTERED}, such as 'Gold   '",
            expected_rows=(),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) fails on a number it would print as a star",
            column_type="VARCHAR(5)",
            source_type="INT",
            tier="123456",
            expected_return_code=1,
            expected_fragment=f"VARCHAR(5) {_ALTERED}, such as '123456'",
            expected_rows=(),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) holds a number that fits",
            column_type="VARCHAR(5)",
            source_type="INT",
            tier="12345",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("12345",),),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) fails on a datetime it would cut",
            column_type="VARCHAR(5)",
            source_type="DATETIME",
            tier="2026-12-24T10:00:00",
            expected_return_code=1,
            expected_fragment=f"VARCHAR(5) {_ALTERED}, such as 'Dec 24 2026 10:00AM'",
            expected_rows=(),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(30) fails on national text it would change",
            column_type="VARCHAR(30)",
            source_type="NVARCHAR(30)",
            tier="Płatinum Ωmega",
            expected_return_code=1,
            expected_fragment=f"VARCHAR(30) {_ALTERED}, such as 'Płatinum Ωmega'",
            expected_rows=(),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(30) holds national text it can store",
            column_type="VARCHAR(30)",
            source_type="NVARCHAR(30)",
            tier="Platinum",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Platinum",),),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(5) holds padded CHAR text that fits",
            column_type="VARCHAR(5)",
            source_type="CHAR(10)",
            tier="Gold",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold ",),),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared VARCHAR(8) keeps a binary value's bytes",
            column_type="VARCHAR(8)",
            source_type="VARBINARY(16)",
            tier="Gold",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("G\x00o\x00l\x00d\x00",),),
        ),
        SqlServerDeclaredLengthE2ETestCase(
            description="a declared CHAR(10) pads shorter text",
            column_type="CHAR(10)",
            source_type="VARCHAR(8)",
            tier="Gold",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold      ",),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_declared_text_length_when_building_on_sqlserver_then_text_never_changes_silently(
    test_case: SqlServerDeclaredLengthE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_length")
    relation: str = relation_name(schema_name=schema_name, name="tiers")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_length",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_length", schema_name=schema_name, config=config
                ),
                "sql/models/tiers.sql": _DECLARED_TABLE.format(
                    column_type=test_case.column_type,
                    source_type=test_case.source_type,
                    tier=test_case.tier,
                ),
            },
        )

        build: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = build.stdout + build.stderr
        assert build.returncode == test_case.expected_return_code, output
        assert test_case.expected_fragment in output, output
        assert (
            fetch_sqlserver_rows(
                sql=f"IF OBJECT_ID(N'{relation}') IS NULL SELECT N'' AS tier WHERE 1 = 0 "
                f"ELSE SELECT tier FROM {relation}",
                config=config,
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerIgnoredMicrobatchTextE2ETestCase(
            description="a later batch's national text fails and earlier batches stay",
            later_rows=(
                "(2, '2026-01-01T02:15:00', N'Silver'), "
                "(3, '2026-01-01T03:15:00', N'Płatinum Ωmega')"
            ),
            expected_fragment="varchar(30) would cut or change, such as 'Płatinum Ωmega'",
            expected_rows=(("Gold",), ("Silver",)),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_ignoring_microbatch_when_a_later_batch_holds_text_varchar_would_change_then_it_fails(
    tmp_path: Path,
    test_case: SqlServerIgnoredMicrobatchTextE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_ignore")
    relation: str = relation_name(schema_name=schema_name, name="tiers")
    source: str = relation_name(schema_name=schema_name, name="raw_tiers")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        execute_sqlserver_sql(
            sql=(
                f"CREATE TABLE {source} (id INT, loaded_at DATETIME2, tier NVARCHAR(30)); "
                f"INSERT INTO {source} VALUES (1, '2026-01-01T00:15:00', N'Gold')"
            ),
            config=config,
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_ignore",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_ignore", schema_name=schema_name, config=config
                ),
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_tiers\n    description: Tiers.\n"
                    f"    schema: {schema_name}\n    table: raw_tiers\n"
                ),
                "sql/models/tiers.sql": _IGNORING_MICROBATCH,
            },
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_sqlserver_sql(
            sql=(
                f"ALTER TABLE {relation} ALTER COLUMN tier VARCHAR(30); "
                f"INSERT INTO {source} VALUES {test_case.later_rows}"
            ),
            config=config,
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = second.stdout + second.stderr
        assert (first.returncode, second.returncode) == (0, 1), first.stdout + output
        assert test_case.expected_fragment in output, output
        assert (
            fetch_sqlserver_rows(sql=f"SELECT tier FROM {relation} ORDER BY id", config=config)
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerSourceTextE2ETestCase(
            description="a source column declared VARCHAR(5) holds text that fits",
            stored_type="NVARCHAR(30)",
            declared_type="VARCHAR(5)",
            tier="Gold",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",),),
        ),
        SqlServerSourceTextE2ETestCase(
            description="a source column declared VARCHAR(5) fails on longer text",
            stored_type="NVARCHAR(30)",
            declared_type="VARCHAR(5)",
            tier="Platinum",
            expected_return_code=1,
            expected_fragment=_SOURCE_ALTERED.format(declared_type="VARCHAR(5)")
            + ", such as Platinum",
            expected_rows=(),
        ),
        SqlServerSourceTextE2ETestCase(
            description="a source column declared VARCHAR(30) fails on national text it would change",
            stored_type="NVARCHAR(30)",
            declared_type="VARCHAR(30)",
            tier="Płatinum Ωmega",
            expected_return_code=1,
            expected_fragment=_SOURCE_ALTERED.format(declared_type="VARCHAR(30)")
            + ", such as Płatinum Ωmega",
            expected_rows=(),
        ),
        SqlServerSourceTextE2ETestCase(
            description="a padded CHAR source column declared VARCHAR(5) keeps text that fits",
            stored_type="CHAR(10)",
            declared_type="VARCHAR(5)",
            tier="Gold",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold ",),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_declared_source_text_type_when_building_on_sqlserver_then_text_never_changes_silently(
    test_case: SqlServerSourceTextE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_source_text")
    relation: str = relation_name(schema_name=schema_name, name="tiers")
    source: str = relation_name(schema_name=schema_name, name="raw_tiers")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        execute_sqlserver_sql(
            sql=(
                f"CREATE TABLE {source} (id INT, tier {test_case.stored_type}); "
                f"INSERT INTO {source} VALUES (1, N'{test_case.tier}')"
            ),
            config=config,
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="source_text",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="source_text", schema_name=schema_name, config=config
                ),
                "sql/sources/raw.yml": _SOURCE_YAML.format(
                    schema_name=schema_name, declared_type=test_case.declared_type
                ),
                "sql/models/tiers.sql": _SOURCE_MODEL,
            },
        )

        build: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = build.stdout + build.stderr
        assert build.returncode == test_case.expected_return_code, output
        assert test_case.expected_fragment in output, output
        assert (
            fetch_sqlserver_rows(
                sql=f"IF OBJECT_ID(N'{relation}') IS NULL SELECT N'' AS tier WHERE 1 = 0 "
                f"ELSE SELECT tier FROM {relation}",
                config=config,
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerRecodedTextE2ETestCase(
            description="an append fails on text the target's code page would change",
            model=_RECODED_APPEND,
            later_tier="Ωmega",
            expected_return_code=1,
            expected_fragment=_RECODED_FRAGMENT,
            expected_rows=(("Gold",),),
        ),
        SqlServerRecodedTextE2ETestCase(
            description="a merge fails on text the target's code page would change",
            model=_RECODED_MERGE,
            later_tier="Ωmega",
            expected_return_code=1,
            expected_fragment=_RECODED_FRAGMENT,
            expected_rows=(("Gold",),),
        ),
        SqlServerRecodedTextE2ETestCase(
            description="a merge keeps text the target's code page holds",
            model=_RECODED_MERGE,
            later_tier="Silver",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",), ("Silver",)),
        ),
        SqlServerRecodedTextE2ETestCase(
            description="a microbatch fails on text the target's code page would change",
            model=_RECODED_MICROBATCH,
            later_tier="Ωmega",
            expected_return_code=1,
            expected_fragment=_RECODED_FRAGMENT,
            expected_rows=(("Gold",),),
        ),
        SqlServerRecodedTextE2ETestCase(
            description="a snapshot fails on text the target's code page would change",
            model=_RECODED_SNAPSHOT,
            later_tier="Ωmega",
            expected_return_code=1,
            expected_fragment=_RECODED_FRAGMENT,
            expected_rows=(("Gold",),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_target_column_in_another_code_page_when_building_again_on_sqlserver_then_text_never_changes_silently(
    tmp_path: Path,
    test_case: SqlServerRecodedTextE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_recoded")
    relation: str = relation_name(schema_name=schema_name, name="tiers")
    source: str = relation_name(schema_name=schema_name, name="raw_tiers")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        execute_sqlserver_sql(
            sql=(
                f"CREATE TABLE {source} (id INT, loaded_at DATETIME2, "
                "tier VARCHAR(30) COLLATE Latin1_General_100_CI_AS_SC_UTF8); "
                f"INSERT INTO {source} VALUES (1, '2026-01-01T00:15:00', N'Gold')"
            ),
            config=config,
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="text_recoded",
            repo_files={
                "sqlbuild_project.toml": build_sqlserver_project_toml(
                    project_name="text_recoded", schema_name=schema_name, config=config
                ),
                "sql/sources/raw.yml": (
                    "sources:\n  - name: raw_tiers\n    description: Tiers.\n"
                    f"    schema: {schema_name}\n    table: raw_tiers\n"
                ),
                "sql/models/tiers.sql": test_case.model,
            },
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_sqlserver_sql(
            sql=(
                f"ALTER TABLE {relation} ALTER COLUMN tier VARCHAR(30) "
                "COLLATE Latin1_General_CI_AS; "
                f"INSERT INTO {source} VALUES "
                f"(2, '2026-01-01T02:15:00', N'{test_case.later_tier}')"
            ),
            config=config,
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = second.stdout + second.stderr
        assert (first.returncode, second.returncode) == (0, test_case.expected_return_code), (
            first.stdout + output
        )
        assert test_case.expected_fragment in output, output
        assert (
            fetch_sqlserver_rows(sql=f"SELECT tier FROM {relation} ORDER BY id", config=config)
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
