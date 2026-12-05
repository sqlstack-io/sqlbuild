from __future__ import annotations

from pathlib import Path
from typing import Any

import duckdb
import pytest

from tests.integration.src.sqlbuild.cli.commands.main.loads._test_types import (
    CaseOnlyColumnTestCase,
    ExistingNamesTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.loads.helpers import (
    DATABASE_FILE,
    CliRun,
    files_load,
    land_file,
    loader_file,
    managed_source,
    query,
    run_sqb,
    write_project,
)

_FIXTURE: Path = (
    Path(__file__).resolve().parents[8] / "benchmarks/duckshop/edge_cases/loads/existing_names"
)
_UPPER_TOTALS: tuple[str, ...] = tuple(
    statement.strip()
    for statement in (_FIXTURE / "existing.sql").read_text().split(";")
    if statement.strip()
)
_MANAGED_TOTALS: str = (_FIXTURE / "order_totals.yml").read_text()
_TOTALS_LOADER: tuple[str, str] = (
    "python/nodes/loaders/order_totals/loader.py",
    (_FIXTURE / "order_totals.py").read_text(),
)
_TOTALS_MODEL: str = (_FIXTURE / "totals_read.sql").read_text()
_LOWER_TOTALS: tuple[str, ...] = tuple(
    statement.replace("raw.ORDER_TOTALS", "raw.order_totals") for statement in _UPPER_TOTALS
)
_TOTALS_COLUMNS: str = _MANAGED_TOTALS.split("    managed: true\n")[1]
_TOTALS_CSV: str = (
    "ID,x_return_rate:mean,to_,LOADED_AT,refund_share_P,New Metric\n"
    "2,0.25,warehouse,2026-11-01,0.5,7\n"
)
_KEPT_COLUMNS: tuple[str, ...] = (
    "ID",
    "X_RETURN_RATE:MEAN",
    "TO_",
    "LOADED_AT",
    "REFUND_SHARE_P",
    "new_metric",
)
_KEPT_ROW: tuple[Any, ...] = (2, 0.25, "warehouse", "2026-11-01", 0.5, 7)
_SCORES: tuple[str, ...] = ("CREATE TABLE raw.RAW_SCORES (ID BIGINT, SCORE BIGINT)",)
_DUCKDB_CONNECTION: str = '[connections.local]\ndatabase = "shop.duckdb"\n'
_SNOWFLAKE_CONNECTION: str = (
    '[connections.local]\naccount = "example"\nuser = "builder"\npassword = "unused"\n'
    'database = "SHOP"\nwarehouse = "BUILD"\n'
)
_READ_SQL: str = "SELECT id, return_rate FROM dev.totals_read WHERE id = 2"


@pytest.mark.parametrize(
    "test_case",
    [
        ExistingNamesTestCase(
            description="a load: into an upper-case table keeps its names, and a model reads them",
            existing=_UPPER_TOTALS,
            sources_yml=files_load(
                table_name="ORDER_TOTALS",
                source="totals",
                entry="    table: ORDER_TOTALS\n" + _TOTALS_COLUMNS,
            ),
            landed=(("1.csv", _TOTALS_CSV),),
            args=("build", "--reload"),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_rows=(_KEPT_ROW,),
            models=(
                (
                    "totals_read",
                    _TOTALS_MODEL.replace('__source("order_totals")', '__source("totals")'),
                ),
            ),
            expected_reads=((_READ_SQL, ((2, 0.25),)),),
        ),
        ExistingNamesTestCase(
            description="a load: merging into the upper-case table keeps its names",
            existing=_UPPER_TOTALS,
            sources_yml=files_load(
                table_name="ORDER_TOTALS",
                source="totals",
                entry="    table: ORDER_TOTALS\n" + _TOTALS_COLUMNS,
            ).replace("write_strategy: append", "write_strategy: merge\n  unique_key: [ID]"),
            landed=(("1.csv", _TOTALS_CSV),),
            args=("load",),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_rows=(_KEPT_ROW,),
        ),
        ExistingNamesTestCase(
            description="a load: spelling the upper-case table in lower case loads into it",
            existing=_UPPER_TOTALS,
            sources_yml=files_load(
                table_name="order_totals", source="order_totals", entry=_TOTALS_COLUMNS
            ),
            landed=(("1.csv", _TOTALS_CSV),),
            args=("load", "--reload"),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_rows=(_KEPT_ROW,),
        ),
        ExistingNamesTestCase(
            description="an @loader into the upper-case table keeps its names, and a model reads them",
            existing=_UPPER_TOTALS,
            sources_yml=_MANAGED_TOTALS,
            files=(_TOTALS_LOADER,),
            args=("build",),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_rows=(_KEPT_ROW,),
            models=(("totals_read", _TOTALS_MODEL),),
            expected_reads=((_READ_SQL, ((2, 0.25),)),),
        ),
        ExistingNamesTestCase(
            description="an @loader column x_P loads into the table's X_P",
            existing=("CREATE TABLE raw.RAW_METRICS (READING_ID BIGINT, X_P DOUBLE)",),
            sources_yml=managed_source(
                "raw_metrics",
                "    columns:\n      - name: reading_id\n        type: BIGINT\n"
                "      - name: x_p\n        type: DOUBLE\n",
            ),
            files=(loader_file("raw_metrics", [{"reading_id": 2, "x_P": 2.0}]),),
            args=("load",),
            expected_exit=0,
            expected_table="RAW_METRICS",
            expected_columns=("READING_ID", "X_P"),
            expected_rows=((2, 2.0),),
        ),
        ExistingNamesTestCase(
            description="control: the same table stored in lower case loads the same way",
            existing=_LOWER_TOTALS,
            sources_yml=_MANAGED_TOTALS,
            files=(_TOTALS_LOADER,),
            args=("load",),
            expected_exit=0,
            expected_table="order_totals",
            expected_columns=_KEPT_COLUMNS,
            expected_rows=(_KEPT_ROW,),
        ),
        ExistingNamesTestCase(
            description="control: with no table yet, the @loader's table and columns take snake_case",
            existing=(),
            sources_yml=managed_source("raw_orders"),
            files=(loader_file("raw_orders", [{"OrderID": 2, "Order Total": 9.5}]),),
            args=("load",),
            expected_exit=0,
            expected_table="raw_orders",
            expected_columns=("order_id", "order_total"),
            expected_rows=((2, 9.5),),
        ),
        ExistingNamesTestCase(
            description="a source's table: RAW_SCORES reads the load's existing RAW_SCORES",
            existing=_SCORES,
            sources_yml=files_load(
                table_name="RAW_SCORES", source="scores", entry="    table: RAW_SCORES\n"
            ),
            landed=(("1.csv", "ID,SCORE\n2,5\n"),),
            args=("load", "--reload"),
            expected_exit=0,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_rows=((2, 5),),
        ),
        ExistingNamesTestCase(
            description="control: table: RAW_SCORES with no table yet reads the new raw_scores",
            existing=(),
            sources_yml=files_load(
                table_name="RAW_SCORES", source="scores", entry="    table: RAW_SCORES\n"
            ),
            landed=(("1.csv", "ID,SCORE\n2,5\n"),),
            args=("load",),
            expected_exit=0,
            expected_table="raw_scores",
            expected_columns=("id", "score"),
            expected_rows=((2, 5),),
        ),
        ExistingNamesTestCase(
            description="selecting the source whose table: is RAW_SCORES loads the existing RAW_SCORES",
            existing=_SCORES,
            sources_yml=files_load(
                table_name="RAW_SCORES", source="scores", entry="    table: RAW_SCORES\n"
            ),
            landed=(("1.csv", "ID,SCORE\n2,5\n"),),
            args=("load", "--reload", "--select", "source:scores"),
            expected_exit=0,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_rows=((2, 5),),
        ),
        ExistingNamesTestCase(
            description="control: selecting that source with no table yet loads the new raw_scores",
            existing=(),
            sources_yml=files_load(
                table_name="RAW_SCORES", source="scores", entry="    table: RAW_SCORES\n"
            ),
            landed=(("1.csv", "ID,SCORE\n2,5\n"),),
            args=("load", "--select", "source:scores"),
            expected_exit=0,
            expected_table="raw_scores",
            expected_columns=("id", "score"),
            expected_rows=((2, 5),),
        ),
        ExistingNamesTestCase(
            description="an @loader yielding Score and SCORE into SCORE fails naming both",
            existing=_SCORES,
            sources_yml=managed_source("raw_scores"),
            files=(loader_file("raw_scores", [{"ID": 2, "Score": 1, "SCORE": 2}]),),
            args=("load",),
            expected_exit=1,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_fragment='columns "SCORE" and "Score" now both load as SCORE',
        ),
        ExistingNamesTestCase(
            description="a load: of Score and SCORE into SCORE fails naming both",
            existing=_SCORES,
            sources_yml=files_load(table_name="RAW_SCORES", source="raw_scores"),
            landed=(("1.csv", "ID,Score,SCORE\n2,1,2\n"),),
            args=("load",),
            expected_exit=1,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_fragment='columns "SCORE" and "Score" now both load as SCORE',
        ),
        ExistingNamesTestCase(
            description="--reload fails the same pair the same way, as the rebuilt table keeps SCORE",
            existing=_SCORES,
            sources_yml=files_load(table_name="RAW_SCORES", source="raw_scores"),
            landed=(("1.csv", "ID,Score,SCORE\n2,1,2\n"),),
            args=("load", "--reload"),
            expected_exit=1,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_fragment='columns "SCORE" and "Score" now both load as SCORE',
        ),
        ExistingNamesTestCase(
            description="an @loader named in upper case is refused as a source identity",
            existing=_UPPER_TOTALS,
            sources_yml=_MANAGED_TOTALS.replace("name: order_totals", "name: ORDER_TOTALS"),
            files=(loader_file("ORDER_TOTALS", [{"ID": 2}]),),
            args=("load",),
            expected_exit=1,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS[:-1],
            expected_fragment=(
                "A source named 'order_totals' still reads, and loads into, an existing table "
                "'ORDER_TOTALS'"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_table_another_tool_made_when_loading_then_its_names_are_kept_by_the_warehouses_rules(
    test_case: ExistingNamesTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=test_case.sources_yml,
        models=dict(test_case.models),
        files=test_case.files,
    )
    for name, text in test_case.landed:
        land_file(root=tmp_path, name=name, text=text)
    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(project_dir / DATABASE_FILE))
    try:
        connection.execute("CREATE SCHEMA raw")
        for statement in test_case.existing:
            connection.execute(statement)
    finally:
        connection.close()

    run: CliRun = run_sqb(project_dir=project_dir, args=test_case.args, capsys=capsys)

    tables: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT table_name FROM information_schema.tables WHERE table_schema = 'raw' "
        "AND table_name NOT LIKE '\\_sql%' ESCAPE '\\' ORDER BY 1",
    )
    columns: tuple[str, ...] = tuple(
        str(row[0])
        for row in query(
            project_dir=project_dir,
            sql="SELECT column_name FROM information_schema.columns WHERE table_schema = 'raw' "
            f"AND table_name = '{test_case.expected_table}' "
            "AND column_name NOT LIKE '\\_sqlload%' ESCAPE '\\' ORDER BY ordinal_position",
        )
    )
    assert run.exit_code == test_case.expected_exit, run.output
    assert test_case.expected_fragment in run.output, run.output
    assert tables == [(test_case.expected_table,)], test_case.description
    assert columns == test_case.expected_columns, test_case.description
    selected: str = ", ".join(f'"{column}"' for column in columns)
    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql=f'SELECT {selected} FROM raw."{test_case.expected_table}" WHERE "{columns[0]}" = 2',
    )
    assert rows == list(test_case.expected_rows), test_case.description
    for sql, expected in test_case.expected_reads:
        assert query(project_dir=project_dir, sql=sql) == list(expected), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        CaseOnlyColumnTestCase(
            description="Snowflake: a column declared in another case than the model reads names both",
            adapter="snowflake",
            connection=_SNOWFLAKE_CONNECTION,
            declared='"x_return_rate:mean"',
            read='"X_RETURN_RATE:MEAN"',
            expected_exit=1,
            expected_fragments=(
                "Unknown column 'X_RETURN_RATE:MEAN' in totals; 'totals' declares "
                "'x_return_rate:mean', which differs from 'X_RETURN_RATE:MEAN' only in case",
            ),
        ),
        CaseOnlyColumnTestCase(
            description="Snowflake control: the column declared as stored compiles",
            adapter="snowflake",
            connection=_SNOWFLAKE_CONNECTION,
            declared='"X_RETURN_RATE:MEAN"',
            read='"X_RETURN_RATE:MEAN"',
            expected_exit=0,
            expected_fragments=(),
        ),
        CaseOnlyColumnTestCase(
            description="Snowflake: a name equal to the declared one is never called a case difference",
            adapter="snowflake",
            connection=_SNOWFLAKE_CONNECTION,
            declared="amount",
            read='"amount"',
            expected_exit=1,
            expected_fragments=("Unknown column 'amount' in totals",),
            unexpected_fragments=("only in case",),
        ),
        CaseOnlyColumnTestCase(
            description="DuckDB control: names resolve ignoring case, so it compiles",
            adapter="duckdb",
            connection=_DUCKDB_CONNECTION,
            declared='"x_return_rate:mean"',
            read='"X_RETURN_RATE:MEAN"',
            expected_exit=0,
            expected_fragments=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_declared_column_in_another_case_when_compiling_then_b002_names_both_spellings(
    test_case: CaseOnlyColumnTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = tmp_path / "project"
    (project_dir / "sql" / "sources").mkdir(parents=True)
    (project_dir / "sql" / "models").mkdir(parents=True)
    (project_dir / "sqlbuild_project.toml").write_text(
        f'name = "shop_project"\nadapter = "{test_case.adapter}"\ndefault_target = "dev"\n\n'
        f'{test_case.connection}\n[targets.dev]\nconnection = "local"\nschema = "dev"\ndatabase = "SHOP"\n'
    )
    (project_dir / "sql" / "sources" / "shop.yml").write_text(
        "sources:\n  - name: totals\n    schema: raw\n    description: Order totals\n"
        "    contract: enforced\n    columns:\n      - name: id\n        type: BIGINT\n"
        f"      - name: '{test_case.declared}'\n        type: DOUBLE\n"
    )
    (project_dir / "sql" / "models" / "totals_read.sql").write_text(
        'MODEL (materialized view, description "Order totals as read");\n\n'
        f'select id, {test_case.read} as return_rate from __source("totals")\n'
    )

    run: CliRun = run_sqb(project_dir=project_dir, args=("compile",), capsys=capsys)

    assert run.exit_code == test_case.expected_exit, run.output
    for fragment in test_case.expected_fragments:
        assert fragment in run.output, run.output
    for fragment in test_case.unexpected_fragments:
        assert fragment not in run.output, run.output
