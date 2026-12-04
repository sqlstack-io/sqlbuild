from __future__ import annotations

from pathlib import Path
from typing import Any

import duckdb
import pytest

from tests.integration.src.sqlbuild.cli.commands.main.loads._test_types import (
    ExistingNamesTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.loads.helpers import (
    DATABASE_FILE,
    CliRun,
    land_file,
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


def _files_load(
    *, table_name: str, source: str, table: str = "", columns: str = ""
) -> str:
    """A files load appending `orders/` into `table_name`, filling source `source`."""

    table_line: str = f"    table: {table}\n" if table else ""
    return (
        "load:\n  name: shop\n  kind: files\n  connection: landing\n  path: orders/\n"
        f"  format: csv\n  write_strategy: append\n  table_name: {table_name}\n"
        f"sources:\n  - name: {source}\n    description: Order totals\n{table_line}{columns}"
    )


def _managed(source: str, columns: str = "") -> str:
    """A managed source filled by the `@loader` of the same name."""

    return (
        f"sources:\n  - name: {source}\n    description: Order totals\n    managed: true\n{columns}"
    )


def _loader(name: str, rows: list[dict[str, Any]]) -> tuple[str, str]:
    """The `@loader` file of `name`, yielding `rows` as spelled."""

    return (
        f"python/nodes/loaders/{name}/loader.py",
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(write_strategy='append')\n"
        f"def {name}(ctx):\n"
        "    '''Rows another tool used to load, spelled as the source spells them.'''\n"
        f"    return {rows!r}\n",
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ExistingNamesTestCase(
            description="a load: into an upper-case table keeps its names, and a model reads them",
            existing=_UPPER_TOTALS,
            sources_yml=_files_load(
                table_name="ORDER_TOTALS",
                source="totals",
                table="ORDER_TOTALS",
                columns=_TOTALS_COLUMNS,
            ),
            landed=_TOTALS_CSV,
            args=("build", "--reload"),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_row=_KEPT_ROW,
            model=_TOTALS_MODEL.replace('__source("order_totals")', '__source("totals")'),
        ),
        ExistingNamesTestCase(
            description="a load: merging into the upper-case table keeps its names",
            existing=_UPPER_TOTALS,
            sources_yml=_files_load(
                table_name="ORDER_TOTALS",
                source="totals",
                table="ORDER_TOTALS",
                columns=_TOTALS_COLUMNS,
            ).replace("write_strategy: append", "write_strategy: merge\n  unique_key: [ID]"),
            landed=_TOTALS_CSV,
            args=("load",),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_row=_KEPT_ROW,
        ),
        ExistingNamesTestCase(
            description="a load: spelling the upper-case table in lower case loads into it",
            existing=_UPPER_TOTALS,
            sources_yml=_files_load(
                table_name="order_totals", source="order_totals", columns=_TOTALS_COLUMNS
            ),
            landed=_TOTALS_CSV,
            args=("load", "--reload"),
            expected_exit=0,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS,
            expected_row=_KEPT_ROW,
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
            expected_row=_KEPT_ROW,
            model=_TOTALS_MODEL,
        ),
        ExistingNamesTestCase(
            description="an @loader column x_P loads into the table's X_P",
            existing=("CREATE TABLE raw.RAW_METRICS (READING_ID BIGINT, X_P DOUBLE)",),
            sources_yml=_managed(
                "raw_metrics",
                "    columns:\n      - name: reading_id\n        type: BIGINT\n"
                "      - name: x_p\n        type: DOUBLE\n",
            ),
            files=(_loader("raw_metrics", [{"reading_id": 2, "x_P": 2.0}]),),
            args=("load",),
            expected_exit=0,
            expected_table="RAW_METRICS",
            expected_columns=("READING_ID", "X_P"),
            expected_row=(2, 2.0),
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
            expected_row=_KEPT_ROW,
        ),
        ExistingNamesTestCase(
            description="control: with no table yet, the @loader's table and columns take snake_case",
            existing=(),
            sources_yml=_managed("raw_orders"),
            files=(_loader("raw_orders", [{"OrderID": 2, "Order Total": 9.5}]),),
            args=("load",),
            expected_exit=0,
            expected_table="raw_orders",
            expected_columns=("order_id", "order_total"),
            expected_row=(2, 9.5),
        ),
        ExistingNamesTestCase(
            description="a source's table: RAW_SCORES reads the load's existing RAW_SCORES",
            existing=_SCORES,
            sources_yml=_files_load(table_name="RAW_SCORES", source="scores", table="RAW_SCORES"),
            landed="ID,SCORE\n2,5\n",
            args=("load", "--reload"),
            expected_exit=0,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_row=(2, 5),
        ),
        ExistingNamesTestCase(
            description="control: table: RAW_SCORES with no table yet reads the new raw_scores",
            existing=(),
            sources_yml=_files_load(table_name="RAW_SCORES", source="scores", table="RAW_SCORES"),
            landed="ID,SCORE\n2,5\n",
            args=("load",),
            expected_exit=0,
            expected_table="raw_scores",
            expected_columns=("id", "score"),
            expected_row=(2, 5),
        ),
        ExistingNamesTestCase(
            description="an @loader yielding Score and SCORE into SCORE fails naming both",
            existing=_SCORES,
            sources_yml=_managed("raw_scores"),
            files=(_loader("raw_scores", [{"ID": 2, "Score": 1, "SCORE": 2}]),),
            args=("load",),
            expected_exit=1,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_fragment='columns "SCORE" and "Score" now both load as SCORE',
        ),
        ExistingNamesTestCase(
            description="a load: of Score and SCORE into SCORE fails naming both",
            existing=_SCORES,
            sources_yml=_files_load(table_name="RAW_SCORES", source="raw_scores"),
            landed="ID,Score,SCORE\n2,1,2\n",
            args=("load",),
            expected_exit=1,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE"),
            expected_fragment='columns "SCORE" and "Score" now both load as SCORE',
        ),
        ExistingNamesTestCase(
            description="--reload rebuilds the table, so SCORE keeps its column and Score is numbered",
            existing=_SCORES,
            sources_yml=_files_load(table_name="RAW_SCORES", source="raw_scores"),
            landed="ID,Score,SCORE\n2,1,2\n",
            args=("load", "--reload"),
            expected_exit=0,
            expected_table="RAW_SCORES",
            expected_columns=("ID", "SCORE_1", "SCORE"),
            expected_row=(2, 1, 2),
        ),
        ExistingNamesTestCase(
            description="an @loader named in upper case is refused as a source identity",
            existing=_UPPER_TOTALS,
            sources_yml=_MANAGED_TOTALS.replace("name: order_totals", "name: ORDER_TOTALS"),
            files=(_loader("ORDER_TOTALS", [{"ID": 2}]),),
            args=("load",),
            expected_exit=1,
            expected_table="ORDER_TOTALS",
            expected_columns=_KEPT_COLUMNS[:-1],
            expected_fragment="error[D016]: Invalid source identity 'ORDER_TOTALS'",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_table_another_tool_made_when_loading_then_its_names_are_kept_by_the_warehouses_rules(
    test_case: ExistingNamesTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    models: dict[str, str] = {"totals_read": test_case.model} if test_case.model else {}
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=test_case.sources_yml, models=models, files=test_case.files
    )
    if test_case.landed:
        land_file(root=tmp_path, name="1.csv", text=test_case.landed)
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
    if test_case.expected_row:
        selected: str = ", ".join(f'"{column}"' for column in columns)
        rows: list[tuple[Any, ...]] = query(
            project_dir=project_dir,
            sql=f'SELECT {selected} FROM raw."{test_case.expected_table}" WHERE "{columns[0]}" = 2',
        )
        assert rows == [test_case.expected_row], test_case.description
    if test_case.model:
        read: list[tuple[Any, ...]] = query(
            project_dir=project_dir, sql="SELECT id, return_rate FROM dev.totals_read WHERE id = 2"
        )
        assert read == [(2, 0.25)], test_case.description
