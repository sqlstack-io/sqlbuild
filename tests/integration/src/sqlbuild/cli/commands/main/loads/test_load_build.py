from __future__ import annotations

import base64
import json
import re
import shutil
import threading
import time
from pathlib import Path
from typing import Any, cast

import duckdb
import pytest
from dagnet.runtime.execution_limits._helpers.running import running_steps

import sqlbuild.executor.build._helpers.load_node as load_node_module
import sqlbuild.executor.build.classes.build_scheduler as build_scheduler_module
import sqlbuild.executor.loads.main._run_load as run_load_module
import sqlbuild.executor.loads.main.plan_loads as plan_loads_module
from sqlbuild._native import COMPILE_REUSE_DISABLE_ENV_VAR, DELTA_COMPILE_VERIFY_ENV_VAR, run_cli
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_connection import _SnowflakeConnection
from sqlbuild.executor.loads.constants import LOAD_LISTED_LATER
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from tests.integration.src.sqlbuild.cli.commands.main.loads._test_types import (
    AssetDependencyBuildTestCase,
    CancelledPlanTestCase,
    ChangedFileLoadTestCase,
    DeltaCompileTestCase,
    DependsOnEdgeTestCase,
    DependsOnRefusalTestCase,
    InPlaceRouteTestCase,
    InterruptedLoadTestCase,
    LoadBuildTestCase,
    LoadPlanTestCase,
    MissingPartitionTestCase,
    MissingTableTestCase,
    PhysicalTableTestCase,
    RaisedAfterCommitTestCase,
    RefusedLoadTestCase,
    RoundTripLoadTestCase,
    RoundTripPlanTestCase,
    RoundTripSelectionTestCase,
    StageConnectionTestCase,
    TableReadersTestCase,
    TargetConnectionTestCase,
    TargetDatabaseTestCase,
    TypeChangeRebuildTestCase,
    UnmatchedTableTestCase,
    WidenedLoaderTestCase,
    WindowedLoadTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.loads.helpers import (
    DATABASE_FILE,
    ROUND_TRIPS,
    CliRun,
    land_days,
    land_file,
    loader_file,
    managed_source,
    prepared_orders,
    query,
    round_trip_project,
    run_sqb,
    write_project,
)
from tests.unit.src.sqlbuild.adapters.snowflake.inspection.helpers import (
    FakeRelation,
    RecordingSnowflakeWarehouse,
)
from tests.unit.src.sqlbuild.executor.load_sessions.main.helpers import (
    RecordingSnowflake,
    signing_stub_bucket,
    stub_bucket,
)

_LAKE_LOAD: str = """load:
  name: lake
  kind: files
  connection: lake
  path: src/
  format: csv
  write_strategy: append
  table_name: lake__orders
sources:
  - name: lake__orders
    description: Orders in the lake
"""
# One order file under the lake's `src/`.
_ONE_ORDER: tuple[tuple[str, str], ...] = (("src/1.csv", "id,amount\n1,10\n"),)
# A Snowflake session staging through the user stage, with an existing stage over the lake
# that the lake connection lists.
_FILE_STAGE: dict[str, object] = {
    "load_method": {"type": "internal_user_stage"},
    "file_stage": {"name": "DB.RAW.LAKE_STAGE", "url": "s3://lake-bucket/", "connection": "lake"},
}
_SOURCES: str = """load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  format: csv
  write_strategy: merge
  unique_key: [id]
  order: path
  table_name: shop__orders
sources:
  - name: shop__orders
    description: Orders
    columns:
      - name: id
        type: BIGINT
"""
_ORDER_NAMES: str = """MODEL (
  materialized view,
  description "Order names"
);

select id, name from __source("shop__orders")
"""
_FILES_LOAD: str = """load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  format: csv
  write_strategy: merge
  unique_key: [id]
  order: path
"""
# A files load of `day=N` folders, appending each file once.
_DAILY_LOAD: str = """load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  format: csv
  write_strategy: append
  partition_columns: {day: bigint}
  table_name: shop__orders
sources:
  - name: shop__orders
    description: Orders
"""
# The daily load reading its folders' day as its cursor.
_DAILY_CURSOR_LOAD: str = _DAILY_LOAD.replace(
    "  table_name:", "  cursor_column: day\n  table_name:"
)
# A files load appending each file once, `SETTING` its `on_changed_files`.
_CHANGED_FILES_LOAD: str = """load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  format: csv
  write_strategy: append
  on_changed_files: SETTING
  table_name: shop__orders
sources:
  - name: shop__orders
    description: Orders
"""
# The daily cursor load by date, replacing the last three days on each load, `SETTING` its
# `on_missing_partitions`.
_MISSING_PARTITIONS_LOAD: str = _DAILY_CURSOR_LOAD.replace("day: bigint", "day: date").replace(
    "write_strategy: append",
    "write_strategy: delete_insert\n  lookback: 3d\n  on_missing_partitions: SETTING",
)
# What a plan warns of a loaded day of the range whose folder is gone.
_MISSING_PARTITION_WARNING: str = "1 partition has rows in the table but no files (day=2026-01-02"
_TABLE_OVERRIDE: str = (
    _FILES_LOAD
    + """  table_name: shop__orders
sources:
  - name: orders
    description: Orders
    table: shop__orders
"""
)
_NAMED_TABLE: str = (
    _FILES_LOAD
    + """  table_name: shop_orders
sources:
  - name: shop_orders
    description: Orders
"""
)
# Tables named like the load's table where an unqualified name would find them.
_SHOP_ORDERS_DECOYS: str = (
    "CREATE SCHEMA dev; "
    "CREATE TABLE main.shop_orders AS SELECT 9 AS id, 'main decoy' AS name; "
    "CREATE TABLE dev.shop_orders AS SELECT 8 AS id, 'dev decoy' AS name"
)
_RENAMED_TABLE: str = (
    _FILES_LOAD
    + """  tables:
    shop:
      name: entry_state
sources:
  - name: entry_state
    description: Entry states
"""
)
_REFUND_IDS: str = """MODEL (
  materialized view,
  description "Refund ids"
);

select id from __source("shop__refunds")
"""


_PREP: str = """MODEL (
  materialized view,
  description "Prepared orders",
  tags [nightly]
);

select 1 as id
"""
_PREP_TOTALS: str = """MODEL (
  materialized view,
  description "Prepared order totals",
  tags [nightly]
);

select id from __ref("prep")
"""


_SQL_READING_ASSET: str = '''from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("prep"))
def export_orders(ctx):
    """Export prepared orders."""
'''
_CYCLE_ASSET: str = _SQL_READING_ASSET.replace('model("prep")', 'model("order_names")')
_OTHER: str = """MODEL (
  materialized view,
  description "A model no load depends on"
);

select {value} as id
"""
_DEPENDS_ON_FIXTURE: Path = (
    Path(__file__).resolve().parents[8] / "benchmarks/duckshop/edge_cases/loads/depends_on"
)
_PUBLISH: tuple[tuple[str, str], ...] = (
    ("python/nodes/publish_orders/asset.py", "publish_orders.py"),
)
_READY_ORDERS: tuple[tuple[str, str], ...] = (
    ("python/nodes/ready_orders/loader.py", "ready_orders.py"),
    ("sql/sources/ready_orders.yml", "ready_orders.yml"),
)
_PLAN: tuple[str, ...] = ("plan", "--select", "+order_summary")
# A Snowflake project loading the lake through stage DB.RAW.LAKE_STAGE over the bucket that
# connection stage_bucket reaches; ENDPOINT and STAGE_KEYS are filled in by the test.
_SNOWFLAKE_STAGE_PROJECT: str = """name = "lake_project"
adapter = "snowflake"

[connection]
account = "example"
user = "builder"
database = "DB"
schema = "RAW"
load_method = { type = "external_stage", url = "s3://lake-bucket/", name = "DB.RAW.LAKE_STAGE", \
region = "us-east-1", endpoint = "ENDPOINT", connection = "stage_bucket" }

[connections.lake]
kind = "s3"
bucket = "lake-bucket"
region = "us-east-1"
endpoint = "ENDPOINT"
access_key_id = "lake-key"
secret_access_key = "lake-secret"

[connections.stage_bucket]
kind = "s3"
bucket = "lake-bucket"
region = "us-east-1"
endpoint = "ENDPOINT"
STAGE_KEYS
"""


# A Snowflake project whose target alone names the database: its connection has none.
_TARGET_DATABASE_PROJECT: str = """name = "lake_project"
adapter = "snowflake"
default_target = "live"

[connections.warehouse]
account = "example"
user = "builder"
load_method = { type = "internal_user_stage" }
file_stage = { name = "DB.RAW.LAKE_STAGE", url = "s3://lake-bucket/", connection = "lake" }

[connections.lake]
kind = "s3"
bucket = "lake-bucket"
region = "us-east-1"
endpoint = "ENDPOINT"
access_key_id = "lake-key"
secret_access_key = "lake-secret"

[targets.live]
connection = "warehouse"
database = "DB"
schema = "RAW"
"""
_LAKE_ORDERS_LOAD: str = _LAKE_LOAD.replace("lake__orders", "lake_orders")
_LAKE_ORDER_COUNT: str = """MODEL (
  materialized table,
  description "Orders in the lake"
);

select count(*) as orders from __source("lake_orders")
"""


class _ClosableConnection:
    """A Snowflake connection the plan opens and closes but never queries: SQLLoad's session records."""

    def close(self) -> None:
        pass


_TYPED_LOAD: str = """load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  format: csv
  write_strategy: append
  table_name: shop__orders
sources:
  - name: shop__orders
    description: Orders
    columns:
      - name: id
        type: BIGINT
      - name: payload
        type: {payload}
"""


@pytest.mark.parametrize(
    "test_case",
    [
        LoadPlanTestCase(
            description="a model's plan runs the load for the source it reads",
            selector="order_names",
            expected_load=("shop", False, ("shop__orders",)),
            expected_line_fragment="merge on id",
        ),
        LoadPlanTestCase(
            description="selecting the load runs every table it loads",
            selector="load:shop",
            expected_load=("shop", True, ()),
            expected_line_fragment="raw.shop__orders",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_when_planning_then_the_plan_shows_sqlloads_plan_of_it(
    test_case: LoadPlanTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    land_file(root=tmp_path, name="1.csv", text="id,name\n1,first\n")

    run: CliRun = run_sqb(
        project_dir=project_dir,
        args=("plan", "--json", "--select", test_case.selector),
        capsys=capsys,
    )

    plan: dict[str, Any] = json.loads(run.stdout)
    load: dict[str, Any] = plan["loads"][0]
    assert run.exit_code == 0, run.output
    assert (load["name"], load["every_table"], tuple(load["sources"])) == test_case.expected_load
    assert any(test_case.expected_line_fragment in line for line in load["plan"]), load["plan"]


@pytest.mark.parametrize(
    "test_case",
    [
        InPlaceRouteTestCase(
            description="no load_method: no stage covers the bucket, so the plan prints "
            "SQLLoad's refusal and its fix, and exits 1",
            connection_config={},
            load_lines="",
            column_lines="",
            files=_ONE_ORDER,
            expected_line_fragment="no external stage covers it",
            expected_exit_code=1,
            expected_completion="Plan failed with errors",
        ),
        InPlaceRouteTestCase(
            description="an existing stage over the bucket: the plan prints the in-place route "
            "(endpoint is the stub bucket's)",
            connection_config={
                "load_method": {
                    "type": "external_stage",
                    "url": "s3://lake-bucket/",
                    "name": "DB.RAW.LAKE_STAGE",
                    "region": "us-east-1",
                    "endpoint": "ENDPOINT",
                }
            },
            load_lines="",
            column_lines="",
            files=_ONE_ORDER,
            expected_line_fragment="Snowflake COPYs directly from s3://lake-bucket/src/",
            expected_exit_code=0,
            expected_completion="Plan complete",
        ),
        InPlaceRouteTestCase(
            description="a file_stage beside an internal load_method: its covered files load in place "
            "through the lake connection",
            connection_config=_FILE_STAGE,
            load_lines="",
            column_lines="",
            files=_ONE_ORDER,
            expected_line_fragment="Snowflake COPYs directly from s3://lake-bucket/src/",
            expected_exit_code=0,
            expected_completion="Plan complete",
        ),
        InPlaceRouteTestCase(
            description="in_place_only with only an internal load_method: the files would go through "
            "the loader, so the plan refuses",
            connection_config={"load_method": {"type": "internal_user_stage"}},
            load_lines="  in_place_only: true\n",
            column_lines="",
            files=_ONE_ORDER,
            expected_line_fragment="in_place_only: the destination would not read the files in place",
            expected_exit_code=1,
            expected_completion="Plan failed with errors",
        ),
        InPlaceRouteTestCase(
            description="in_place_only with a file_stage over the files: the plan reads them in place",
            connection_config=_FILE_STAGE,
            load_lines="  in_place_only: true\n",
            column_lines="",
            files=_ONE_ORDER,
            expected_line_fragment="Snowflake COPYs directly from s3://lake-bucket/src/",
            expected_exit_code=0,
            expected_completion="Plan complete",
        ),
        InPlaceRouteTestCase(
            description="a key with a space: Snowflake still reads it in place",
            connection_config=_FILE_STAGE,
            load_lines="  in_place_only: true\n",
            column_lines="",
            files=(("src/New York/1.csv", "id,amount\n1,10\n"),),
            expected_line_fragment="Snowflake COPYs directly from s3://lake-bucket/src/",
            expected_exit_code=0,
            expected_completion="Plan complete",
        ),
        InPlaceRouteTestCase(
            description="a CSV column that looks like a number pinned to text: Snowflake still "
            "reads the files in place",
            connection_config=_FILE_STAGE,
            load_lines="  in_place_only: true\n",
            column_lines="    columns:\n      - name: code\n        type: TEXT\n",
            files=(("src/1.csv", "id,code\n1,1001\n2,1002\n"),),
            expected_line_fragment="Snowflake COPYs directly from s3://lake-bucket/src/",
            expected_exit_code=0,
            expected_completion="Plan complete",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_files_snowflake_reads_in_place_when_planning_then_the_plan_shows_sqlloads_route(
    test_case: InPlaceRouteTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("AWS_ACCESS_KEY_ID", "test")
    monkeypatch.setenv("AWS_SECRET_ACCESS_KEY", "test")
    snowflake: RecordingSnowflake = RecordingSnowflake()
    connection_config: dict[str, object] = {}

    def snowflake_sessions(
        *, session: str, loads: str, table: str | None = None, **_: Any
    ) -> dict[str, dict[str, object]]:
        return load_sessions(
            session=session,
            adapter=cast(BaseAdapter, snowflake),
            connection_config=connection_config,
            base_connection=None,
            database="DB",
            loads=loads,
            table=table,
        )

    monkeypatch.setattr(plan_loads_module, "load_sessions", snowflake_sessions)
    with stub_bucket("lake-bucket", dict(test_case.files)) as endpoint:
        connection_config.update(
            json.loads(json.dumps(test_case.connection_config).replace("ENDPOINT", endpoint))
        )
        project_dir: Path = write_project(
            root=tmp_path,
            sources_yml=_LAKE_LOAD.replace("sources:", f"{test_case.load_lines}sources:", 1)
            + test_case.column_lines,
            models={},
        )
        with (project_dir / "sqlbuild_project.toml").open("a") as project_file:
            project_file.write(
                '\n[connections.lake]\nkind = "s3"\nbucket = "lake-bucket"\n'
                f'region = "us-east-1"\nendpoint = "{endpoint}"\n'
            )
        run: CliRun = run_sqb(
            project_dir=project_dir, args=("plan", "--json", "--select", "load:lake"), capsys=capsys
        )
        text: CliRun = run_sqb(
            project_dir=project_dir, args=("plan", "--select", "load:lake"), capsys=capsys
        )

    lines: list[str] = json.loads(run.stdout)["loads"][0]["plan"]
    completion: str = text.stdout.rstrip().splitlines()[-1]
    sent: str = re.sub(r"(?m)^.*/sqlload/probe/.*$", "", "\n".join(snowflake.sent))
    assert run.exit_code == test_case.expected_exit_code, run.output
    assert (text.exit_code, test_case.expected_completion in completion) == (
        test_case.expected_exit_code,
        True,
    ), text.output
    assert any(test_case.expected_line_fragment in line for line in lines), lines
    assert ("COPY INTO" in sent, "PUT 'file://" in sent) == (False, False), sent


@pytest.mark.parametrize(
    "test_case",
    [
        StageConnectionTestCase(
            description="the stage connection's own keys sign SQLLoad's check of the stage, the lake's its reads",
            stage_keys='access_key_id = "stage-key"\nsecret_access_key = "stage-secret"',
            expected_signer="stage-key",
        ),
        StageConnectionTestCase(
            description="a stage connection without keys checks the stage with the ambient ones",
            stage_keys="",
            expected_signer="ambient-key",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_snowflake_load_method_naming_a_stage_connection_when_planning_then_sqlload_uses_it(
    test_case: StageConnectionTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("AWS_ACCESS_KEY_ID", "ambient-key")
    monkeypatch.setenv("AWS_SECRET_ACCESS_KEY", "ambient-secret")
    monkeypatch.setattr(
        SnowflakeAdapter, "connect", lambda _adapter, _config: _ClosableConnection()
    )
    snowflake: RecordingSnowflake = RecordingSnowflake()

    def snowflake_sessions(
        *,
        session: str,
        loads: str,
        connection_config: dict[str, object],
        table: str | None = None,
        **_: Any,
    ) -> dict[str, dict[str, object]]:
        return load_sessions(
            session=session,
            adapter=cast(BaseAdapter, snowflake),
            connection_config=connection_config,
            base_connection=None,
            database="DB",
            loads=loads,
            table=table,
        )

    monkeypatch.setattr(plan_loads_module, "load_sessions", snowflake_sessions)
    signers: list[str] = []
    with signing_stub_bucket(
        "lake-bucket", {"src/1.csv": "id,amount\n1,10\n"}, signers
    ) as endpoint:
        project_dir: Path = tmp_path / "project"
        (project_dir / "sql" / "sources").mkdir(parents=True)
        _ = (project_dir / "sql" / "sources" / "lake.yml").write_text(_LAKE_LOAD, encoding="utf-8")
        _ = (project_dir / "sqlbuild_project.toml").write_text(
            _SNOWFLAKE_STAGE_PROJECT.replace("ENDPOINT", endpoint).replace(
                "STAGE_KEYS", test_case.stage_keys
            ),
            encoding="utf-8",
        )
        run: CliRun = run_sqb(
            project_dir=project_dir, args=("plan", "--json", "--select", "load:lake"), capsys=capsys
        )

    lines: list[str] = json.loads(run.stdout)["loads"][0]["plan"]
    assert run.exit_code == 0, run.output
    assert any("Snowflake COPYs directly from s3://lake-bucket/src/" in line for line in lines), (
        lines
    )
    assert set(signers) == {"lake-key", test_case.expected_signer}, signers


@pytest.mark.parametrize(
    "test_case",
    [
        TargetDatabaseTestCase(
            description="a session with no current database reads the target's database",
            relation=FakeRelation(database="DB", schema="PUBLIC", name="LAKE_ORDERS"),
            expected_scope='"DB".information_schema',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_target_naming_the_only_database_when_planning_a_table_name_source_then_it_reads_there(
    test_case: TargetDatabaseTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    warehouse: RecordingSnowflakeWarehouse = RecordingSnowflakeWarehouse(
        relations=(test_case.relation,),
        current_database=None,
    )
    monkeypatch.setattr(
        SnowflakeAdapter,
        "connect",
        lambda _adapter, _config: _SnowflakeConnection(warehouse.raw_connection()),
    )
    snowflake: RecordingSnowflake = RecordingSnowflake()

    def snowflake_sessions(
        *,
        session: str,
        loads: str,
        connection_config: dict[str, object],
        table: str | None = None,
        **_: Any,
    ) -> dict[str, dict[str, object]]:
        return load_sessions(
            session=session,
            adapter=cast(BaseAdapter, snowflake),
            connection_config=connection_config,
            base_connection=None,
            database="DB",
            loads=loads,
            table=table,
        )

    monkeypatch.setattr(plan_loads_module, "load_sessions", snowflake_sessions)
    with stub_bucket("lake-bucket", {"src/1.csv": "id,amount\n1,10\n"}) as endpoint:
        project_dir: Path = tmp_path / "project"
        (project_dir / "sql" / "sources").mkdir(parents=True)
        (project_dir / "sql" / "models").mkdir(parents=True)
        _ = (project_dir / "sql" / "sources" / "lake.yml").write_text(_LAKE_ORDERS_LOAD)
        _ = (project_dir / "sql" / "models" / "lake_order_count.sql").write_text(_LAKE_ORDER_COUNT)
        _ = (project_dir / "sqlbuild_project.toml").write_text(
            _TARGET_DATABASE_PROJECT.replace("ENDPOINT", endpoint)
        )
        run: CliRun = run_sqb(
            project_dir=project_dir, args=("plan", "--select", "+lake_order_count"), capsys=capsys
        )

    metadata: list[str] = list(
        filter(lambda sql: "information_schema" in sql, warehouse.attempted_sql)
    )
    assert run.exit_code == 0, run.output
    assert "Plan complete" in run.output, run.output
    assert metadata, warehouse.attempted_sql
    assert all(test_case.expected_scope in sql for sql in metadata), metadata


@pytest.mark.parametrize(
    "test_case",
    [
        LoadBuildTestCase(
            description="a build loads the files, then the model reads them",
            landed=((("1.csv", "id,name\n1,first\n2,second\n"),),),
            expected_rows=((1, "first"), (2, "second")),
        ),
        LoadBuildTestCase(
            description="a later build merges only the new file",
            landed=(
                (("1.csv", "id,name\n1,first\n2,second\n"),),
                (("2.csv", "id,name\n2,second again\n3,third\n"),),
            ),
            expected_rows=((1, "first"), (2, "second again"), (3, "third")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_reading_a_loaded_source_when_building_then_the_load_runs_first(
    test_case: LoadBuildTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    runs: list[CliRun] = []
    for files in test_case.landed:
        for name, text in files:
            land_file(root=tmp_path, name=name, text=text)
        runs.append(run_sqb(project_dir=project_dir, args=("build",), capsys=capsys))

    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id, name FROM dev.order_names ORDER BY id"
    )
    results: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT node_name, status FROM raw._sqlbuild_node_results WHERE node_type = 'load'",
    )

    assert [run.exit_code for run in runs] == [0] * len(runs), [run.output for run in runs]
    assert tuple(rows) == test_case.expected_rows, test_case.description
    assert results == [("shop", "success")] * len(runs), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        WindowedLoadTestCase(
            description="a load with a cursor column loads the window's days, its end included",
            window=("2", "4"),
            expected_plan_fragment="from 2 (--start-cursor-int), below 5 (--end-cursor-int)",
            expected_ids=(2, 3, 4),
        ),
        WindowedLoadTestCase(
            description="a one-day window loads that day alone",
            window=("3", "3"),
            expected_plan_fragment="from 3 (--start-cursor-int), below 4 (--end-cursor-int)",
            expected_ids=(3,),
        ),
        WindowedLoadTestCase(
            description="a date window over a date cursor loads its days, its end included",
            window=("2026-01-02", "2026-01-04"),
            expected_plan_fragment="from 2026-01-02 (--start-cursor-ts), below 2026-01-05 (--end-cursor-ts)",
            expected_ids=(2, 3, 4),
            day_type="date",
            folder="2026-01-{day:02d}",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_window_when_building_a_load_with_a_cursor_then_it_loads_the_window(
    test_case: WindowedLoadTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=_DAILY_CURSOR_LOAD.replace("day: bigint", f"day: {test_case.day_type}"),
        models={},
    )
    land_days(root=tmp_path, days=5, folder=test_case.folder)
    window: tuple[str, ...] = (
        "--select",
        "load:shop",
        "--start-cursor",
        test_case.window[0],
        "--end-cursor",
        test_case.window[1],
    )

    plan: CliRun = run_sqb(project_dir=project_dir, args=("plan", *window), capsys=capsys)
    run: CliRun = run_sqb(project_dir=project_dir, args=("build", *window), capsys=capsys)
    loaded: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id FROM raw.shop__orders ORDER BY id"
    )

    assert plan.exit_code == 0, plan.output
    assert test_case.expected_plan_fragment in plan.output, plan.output
    assert run.exit_code == 0, run.output
    assert tuple(row[0] for row in loaded) == test_case.expected_ids, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedFileLoadTestCase(
            description="fail refuses a loaded file rewritten in place and keeps its rows",
            setting="fail",
            expected_exit_codes=(0, 1),
            expected_second_output="1.csv was rewritten in place since it was loaded",
            expected_ids=(1, 2),
        ),
        ChangedFileLoadTestCase(
            description="append loads the rewritten file's rows beside the old ones",
            setting="append",
            expected_exit_codes=(0, 0),
            expected_second_output="",
            expected_ids=(1, 2, 3),
        ),
        ChangedFileLoadTestCase(
            description="replace swaps the file's old rows for its new ones",
            setting="replace",
            expected_exit_codes=(0, 0),
            expected_second_output="",
            expected_ids=(3,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loaded_file_rewritten_in_place_when_building_then_on_changed_files_decides_its_rows(
    test_case: ChangedFileLoadTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=_CHANGED_FILES_LOAD.replace("SETTING", test_case.setting),
        models={},
    )
    runs: list[CliRun] = []
    for text in ("id,name\n1,first\n2,second\n", "id,name\n3,third rewritten\n"):
        land_file(root=tmp_path, name="1.csv", text=text)
        runs.append(
            run_sqb(project_dir=project_dir, args=("build", "--select", "load:shop"), capsys=capsys)
        )
    loaded: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id FROM raw.shop__orders ORDER BY id"
    )

    assert tuple(run.exit_code for run in runs) == test_case.expected_exit_codes, [
        run.output for run in runs
    ]
    assert test_case.expected_second_output in runs[1].output, runs[1].output
    assert tuple(row[0] for row in loaded) == test_case.expected_ids, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        MissingPartitionTestCase(
            description="warn names the day of the range that has rows but no files",
            setting="warn",
            expected_warned=True,
        ),
        MissingPartitionTestCase(
            description="ignore keeps the day's rows silently",
            setting="ignore",
            expected_warned=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loaded_day_whose_folder_left_when_planning_then_on_missing_partitions_decides_the_warning(
    test_case: MissingPartitionTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=_MISSING_PARTITIONS_LOAD.replace("SETTING", test_case.setting),
        models={},
    )
    land_days(root=tmp_path, days=3, folder="2026-01-{day:02d}")
    built: CliRun = run_sqb(
        project_dir=project_dir, args=("build", "--select", "load:shop"), capsys=capsys
    )
    # The 2nd's folder empties and the 3rd's file changes, so the next load reads the range again.
    days: Path = tmp_path / "landing" / "orders"
    shutil.rmtree(days / "day=2026-01-02")
    (days / "day=2026-01-03" / "1.csv").write_text("id,name\n4,order 4 again\n")

    plan: CliRun = run_sqb(
        project_dir=project_dir, args=("plan", "--select", "load:shop"), capsys=capsys
    )

    assert (built.exit_code, plan.exit_code) == (0, 0), [built.output, plan.output]
    assert (_MISSING_PARTITION_WARNING in plan.output) == test_case.expected_warned, plan.output


@pytest.mark.parametrize(
    "test_case",
    [
        RefusedLoadTestCase(
            description="a window over a load without a cursor column is refused",
            args=("--start-cursor", "2", "--end-cursor", "4"),
            days=5,
            expected_fragment="no selected node uses a cursor",
        ),
        RefusedLoadTestCase(
            description="sqlload refusing an empty folder fails the load with its reason",
            args=(),
            days=0,
            expected_fragment="files found; check the source's path and format",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_that_cannot_run_when_building_then_the_build_fails_saying_why(
    test_case: RefusedLoadTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(root=tmp_path, sources_yml=_DAILY_LOAD, models={})
    land_days(root=tmp_path, days=test_case.days)

    run: CliRun = run_sqb(
        project_dir=project_dir,
        args=("build", "--select", "load:shop", *test_case.args),
        capsys=capsys,
    )

    assert run.exit_code == 1, run.output
    assert test_case.expected_fragment in run.output, run.output
    assert "own code" not in run.output, run.output


@pytest.mark.parametrize(
    "test_case",
    [
        TargetConnectionTestCase(
            description="the project's target points the load at a staging folder",
            roots=(("sqlbuild_project.toml", "staging"),),
            expected_rows=((1, "staging"),),
        ),
        TargetConnectionTestCase(
            description="the local target's value applies over the project target's",
            roots=(("sqlbuild_project.toml", "staging"), ("sqlbuild_local.toml", "mine")),
            expected_rows=((1, "mine"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_target_overriding_a_source_connection_when_building_then_the_load_reads_its_value(
    test_case: TargetConnectionTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    land_file(root=tmp_path, name="1.csv", text="id,name\n1,landing\n")
    for folder in ("staging", "mine"):
        (tmp_path / folder / "orders").mkdir(parents=True)
        (tmp_path / folder / "orders" / "1.csv").write_text(f"id,name\n1,{folder}\n")
    for config_file, folder in test_case.roots:
        with (project_dir / config_file).open("a") as config:
            config.write(
                f'\n[targets.dev.connections.landing]\nroot = "{(tmp_path / folder).as_posix()}"\n'
            )

    run: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id, name FROM dev.order_names ORDER BY id"
    )

    assert run.exit_code == 0, run.output
    assert tuple(rows) == test_case.expected_rows, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        MissingTableTestCase(
            description="planning names the source the load doesn't fill",
            command="plan",
            expected_fragment=(
                "error[S304]: load 'shop' loads no table into 'shop__refunds'; its tables "
                "load into shop__orders"
            ),
        ),
        MissingTableTestCase(
            description="building fails the load before it loads anything",
            command="build",
            expected_fragment=(
                "load 'shop' loads no table into 'shop__refunds'; its tables load into shop__orders"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_reading_a_table_the_load_lacks_when_running_then_it_fails_by_name(
    test_case: MissingTableTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"refund_ids": _REFUND_IDS}
    )
    land_file(root=tmp_path, name="1.csv", text="id,name\n1,first\n")

    run: CliRun = run_sqb(project_dir=project_dir, args=(test_case.command,), capsys=capsys)

    assert run.exit_code != 0, run.output
    assert test_case.expected_fragment in run.output, run.output


@pytest.mark.parametrize(
    "test_case",
    [
        PhysicalTableTestCase(
            description="a source's table: reads the table the load names",
            sources_yml=_TABLE_OVERRIDE,
            source="orders",
            expected_edge=("load:shop", "source:orders"),
            expected_rows=((1, "first"), (2, "second")),
        ),
        PhysicalTableTestCase(
            description="a load table's name fills the source named after it",
            sources_yml=_RENAMED_TABLE,
            source="entry_state",
            expected_edge=("load:shop", "source:entry_state"),
            expected_rows=((1, "first"), (2, "second")),
        ),
        PhysicalTableTestCase(
            description="a files load's table_name fills the source named after it",
            sources_yml=_NAMED_TABLE,
            source="shop_orders",
            expected_edge=("load:shop", "source:shop_orders"),
            expected_rows=((1, "first"), (2, "second")),
        ),
        PhysicalTableTestCase(
            description="a model reads a files load's table_name table without listing its source",
            sources_yml=_FILES_LOAD + "  table_name: shop_orders\n",
            source="shop_orders",
            expected_edge=("load:shop", "source:shop_orders"),
            expected_rows=((1, "first"), (2, "second")),
            decoys=_SHOP_ORDERS_DECOYS,
        ),
        PhysicalTableTestCase(
            description="the source a table_name fills reads the load's table, not a same-named "
            "table in another schema",
            sources_yml=_NAMED_TABLE,
            source="shop_orders",
            expected_edge=("load:shop", "source:shop_orders"),
            expected_rows=((1, "first"), (2, "second")),
            decoys=_SHOP_ORDERS_DECOYS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_source_named_apart_from_its_table_when_building_then_the_load_fills_it(
    test_case: PhysicalTableTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    model: str = _ORDER_NAMES.replace('__source("shop__orders")', f'__source("{test_case.source}")')
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=test_case.sources_yml, models={"order_names": model}
    )
    land_file(root=tmp_path, name="1.csv", text="id,name\n1,first\n2,second\n")
    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(project_dir / DATABASE_FILE))
    try:
        _ = connection.execute(test_case.decoys)
    finally:
        connection.close()

    dag: CliRun = run_sqb(project_dir=project_dir, args=("dag", "--json"), capsys=capsys)
    build: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id, name FROM dev.order_names ORDER BY id"
    )

    edges: set[tuple[str, str]] = {
        (str(edge["from_id"]), str(edge["to_id"])) for edge in json.loads(dag.stdout)["edges"]
    }
    assert (dag.exit_code, build.exit_code) == (0, 0), dag.output + build.output
    assert test_case.expected_edge in edges, edges
    assert tuple(rows) == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        UnmatchedTableTestCase(
            description="a load table's name no source reads",
            sources_yml=_FILES_LOAD + "  tables:\n    shop:\n      name: entry_state\n",
            expected_fragment=(
                "the load's table 'shop' loads into 'entry_state', which no source reads; list a "
                "source named 'entry_state', or one with `table: entry_state`, under `sources:`"
            ),
        ),
        UnmatchedTableTestCase(
            description="a source's table: no table of the load loads into",
            sources_yml=_RENAMED_TABLE
            + "  - name: orders\n    description: Orders\n    table: orders_raw\n",
            expected_fragment=(
                "source 'orders' (table 'orders_raw') matches no table the load 'shop' includes; "
                "its tables load into entry_state, shop__<table>"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_table_and_source_that_dont_meet_when_compiling_then_both_are_named(
    test_case: UnmatchedTableTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(root=tmp_path, sources_yml=test_case.sources_yml, models={})

    run: CliRun = run_sqb(project_dir=project_dir, args=("compile",), capsys=capsys)

    assert run.exit_code != 0, run.output
    assert test_case.expected_fragment in run.output, run.output


@pytest.mark.parametrize(
    "test_case",
    [
        DependsOnEdgeTestCase(
            description="a model entry runs the load after the model",
            depends_on="[model:prep]",
            models=(("prep", _PREP),),
            expected_edges=frozenset({("model:prep", "load:shop")}),
            unexpected_edges=frozenset(),
        ),
        DependsOnEdgeTestCase(
            description="a tag entry runs the load after the tag's end nodes only",
            depends_on="[tag:nightly]",
            models=(("prep", _PREP), ("prep_totals", _PREP_TOTALS)),
            expected_edges=frozenset({("model:prep_totals", "load:shop")}),
            unexpected_edges=frozenset({("model:prep", "load:shop")}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_depending_on_nodes_when_reading_the_dag_then_the_load_follows_them(
    test_case: DependsOnEdgeTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    sources_yml: str = _SOURCES.replace(
        "sources:\n", f"  depends_on: {test_case.depends_on}\nsources:\n", 1
    )
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=sources_yml,
        models={"order_names": _ORDER_NAMES, **dict(test_case.models)},
    )

    dag: CliRun = run_sqb(project_dir=project_dir, args=("dag", "--json"), capsys=capsys)

    edges: set[tuple[str, str]] = {
        (str(edge["from_id"]), str(edge["to_id"])) for edge in json.loads(dag.stdout)["edges"]
    }
    assert dag.exit_code == 0, dag.output
    assert test_case.expected_edges <= edges, edges
    assert not test_case.unexpected_edges & edges, edges


@pytest.mark.parametrize(
    "test_case",
    [
        DependsOnRefusalTestCase(
            description="an entry naming no node",
            depends_on="[model:missing]",
            expected_fragment=(
                "shop.yml:11 load 'shop': depends_on entry 'model:missing' names no model "
                "'missing' in the project"
            ),
        ),
        DependsOnRefusalTestCase(
            description="a depends_on that isn't a list",
            depends_on="model:prep",
            expected_fragment="load 'shop': depends_on must be a list of `kind:name` entries",
        ),
        DependsOnRefusalTestCase(
            description="an entry of a kind a load can't follow",
            depends_on="[table:prep]",
            expected_fragment="load 'shop': depends_on entry 'table:prep' isn't `kind:name`",
        ),
        DependsOnRefusalTestCase(
            description="a job the project doesn't declare",
            depends_on="[job:nightly]",
            expected_fragment=(
                "shop.yml:11 load 'shop' depends on job 'nightly', which the project does not "
                "declare"
            ),
        ),
        DependsOnRefusalTestCase(
            description="a tag no node carries",
            depends_on="[tag:hourly]",
            expected_fragment="load 'shop' depends on tag 'hourly', which no node carries",
        ),
        DependsOnRefusalTestCase(
            description="an asset that reads SQL, without round trips allowed",
            depends_on="[asset:export_orders]",
            expected_fragment=(
                "load 'shop' depends on asset 'export_orders', which reads SQL; a SQLLoad load "
                "can't run that SQL upstream inline"
            ),
            files=(("python/nodes/export_orders/asset.py", _SQL_READING_ASSET),),
        ),
        DependsOnRefusalTestCase(
            description="an asset reading SQL built from the load's own source, with round trips "
            "allowed, is a cycle",
            depends_on="[asset:export_orders]",
            expected_fragment=(
                "load 'shop' is in a dependency cycle: load 'shop' -> asset 'export_orders' -> "
                "model 'order_names' -> source 'shop__orders' -> load 'shop'"
            ),
            files=(
                ("python/nodes/export_orders/asset.py", _CYCLE_ASSET),
                ("sql/models/order_names.sql", _ORDER_NAMES),
            ),
            project_settings=ROUND_TRIPS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_depends_on_naming_nothing_when_compiling_then_it_is_refused_at_its_line(
    test_case: DependsOnRefusalTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    sources_yml: str = _SOURCES.replace(
        "sources:\n", f"  depends_on: {test_case.depends_on}\nsources:\n", 1
    )
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=sources_yml, models={"prep": _PREP}, files=test_case.files
    )
    toml: Path = project_dir / "sqlbuild_project.toml"
    toml.write_text(toml.read_text() + test_case.project_settings)

    run: CliRun = run_sqb(project_dir=project_dir, args=("compile",), capsys=capsys)

    assert run.exit_code != 0, run.output
    assert test_case.expected_fragment in run.output, run.output


@pytest.mark.parametrize(
    "test_case",
    [
        AssetDependencyBuildTestCase(
            description="the asset and the model finish before the load starts",
            args=("build",),
            asset_file="export_orders.py",
            expected_summary="PASS=4  WARN=0  FAIL=0  SKIP=0  TOTAL=4",
            expected_python_results=frozenset({("export_orders", "success"), ("shop", "success")}),
            rows_sql="SELECT id FROM dev.order_names ORDER BY id",
            expected_rows=((1,), (2,)),
        ),
        AssetDependencyBuildTestCase(
            description="selecting only the load leaves its unbuilt dependencies out",
            args=("build", "--select", "load:shop"),
            asset_file="export_orders.py",
            expected_summary="PASS=1  WARN=0  FAIL=0  SKIP=0  TOTAL=1",
            expected_python_results=frozenset({("shop", "success")}),
            rows_sql="SELECT id FROM raw.shop__orders ORDER BY id",
            expected_rows=((1,),),
        ),
        AssetDependencyBuildTestCase(
            description="selecting the load's upstream runs its dependencies first",
            args=("build", "--select", "+load:shop"),
            asset_file="export_orders.py",
            expected_summary="PASS=3  WARN=0  FAIL=0  SKIP=0  TOTAL=3",
            expected_python_results=frozenset({("export_orders", "success"), ("shop", "success")}),
            rows_sql="SELECT id FROM raw.shop__orders ORDER BY id",
            expected_rows=((1,), (2,)),
        ),
        AssetDependencyBuildTestCase(
            description="a failed asset skips the load and what reads it",
            args=("build",),
            asset_file="failing_export_orders.py",
            expected_summary="PASS=1  WARN=0  FAIL=1  SKIP=2  TOTAL=4",
            expected_python_results=frozenset({("export_orders", "failed")}),
            rows_sql=(
                "SELECT count(*) FROM information_schema.tables "
                "WHERE table_name IN ('shop__orders', 'order_names')"
            ),
            expected_rows=((0,),),
        ),
        AssetDependencyBuildTestCase(
            description="a failed loader skips the load and what reads it",
            args=("build",),
            asset_file="export_orders.py",
            expected_summary="FAIL=1  SKIP=2",
            expected_python_results=frozenset(
                {("export_orders", "success"), ("landed_orders", "failed")}
            ),
            rows_sql=(
                "SELECT count(*) FROM information_schema.tables "
                "WHERE table_name IN ('shop__orders', 'order_names')"
            ),
            expected_rows=((0,),),
            depends_on="[asset:export_orders, loader:landed_orders]",
            fixture_files=(
                ("python/nodes/landed_orders/loader.py", "failing_landed_orders.py"),
                ("sql/sources/landed_orders.yml", "landed_orders.yml"),
            ),
        ),
        AssetDependencyBuildTestCase(
            description="selecting the asset's downstream runs the load and what reads it",
            args=("build", "--select", "export_orders+"),
            asset_file="export_orders.py",
            expected_summary="PASS=3  WARN=0  FAIL=0  SKIP=0  TOTAL=3",
            expected_python_results=frozenset({("export_orders", "success"), ("shop", "success")}),
            rows_sql="SELECT id FROM dev.order_names ORDER BY id",
            expected_rows=((1,), (2,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_depending_on_an_asset_when_building_then_the_asset_runs_first(
    test_case: AssetDependencyBuildTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=(_DEPENDS_ON_FIXTURE / "shop.yml")
        .read_text()
        .replace("[asset:export_orders, model:prep]", test_case.depends_on),
        models={
            name: (_DEPENDS_ON_FIXTURE / f"{name}.sql").read_text()
            for name in ("prep", "order_names")
        },
        files=(
            (
                "python/nodes/export_orders/asset.py",
                (_DEPENDS_ON_FIXTURE / test_case.asset_file).read_text(),
            ),
            *(
                (path, (_DEPENDS_ON_FIXTURE / name).read_text())
                for path, name in test_case.fixture_files
            ),
        ),
    )
    land_file(root=tmp_path, name="1.csv", text="id,name\n1,first\n")

    run: CliRun = run_sqb(project_dir=project_dir, args=test_case.args, capsys=capsys)
    results_schemas: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT schema_name FROM duckdb_tables() WHERE table_name = '_sqlbuild_node_results'",
    )
    results: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql=" UNION ALL ".join(
            f"SELECT node_name, status FROM {schema}._sqlbuild_node_results"
            for (schema,) in results_schemas
        ),
    )
    rows: list[tuple[Any, ...]] = query(project_dir=project_dir, sql=test_case.rows_sql)

    assert test_case.expected_summary in run.output, run.output
    assert {(str(name), str(status)) for name, status in results} == (
        test_case.expected_python_results
    )
    assert tuple(rows) == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        DeltaCompileTestCase(
            description="a model entry keeps the delta compile, checked against a full one",
            depends_on="[model:prep]",
            expected_line="delta compile verified",
        ),
        DeltaCompileTestCase(
            description="a tag entry, whose end nodes need the whole project, falls back",
            depends_on="[tag:nightly]",
            expected_line=(
                "Full compile: a load's job: or tag: depends_on needs the whole project's nodes"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_depends_on_when_an_unrelated_model_changes_then_compiling_says_how(
    test_case: DeltaCompileTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv(COMPILE_REUSE_DISABLE_ENV_VAR, "0")
    monkeypatch.setenv(DELTA_COMPILE_VERIFY_ENV_VAR, "1")
    sources_yml: str = _SOURCES.replace(
        "sources:\n", f"  depends_on: {test_case.depends_on}\nsources:\n", 1
    )
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=sources_yml,
        models={"prep": _PREP, "order_names": _ORDER_NAMES, "other": _OTHER.format(value=1)},
    )
    first: CliRun = run_sqb(project_dir=project_dir, args=("compile",), capsys=capsys)
    (project_dir / "sql" / "models" / "other.sql").write_text(_OTHER.format(value=2))

    second: CliRun = run_sqb(project_dir=project_dir, args=("compile",), capsys=capsys)

    assert first.exit_code == 0, first.output
    assert second.exit_code == 0, second.output
    assert test_case.expected_line in second.output, second.output


@pytest.mark.parametrize(
    "test_case",
    [
        RaisedAfterCommitTestCase(
            description="a load raising after two files committed reports their rows",
            landed=(("a.csv", "id,name\n1,a\n"), ("b.csv", "id,name\n2,b\n")),
            expected_rows_loaded=2,
        ),
        RaisedAfterCommitTestCase(
            description="a load raising with nothing committed reports no row count",
            landed=(),
            expected_rows_loaded=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_raising_after_rows_committed_when_building_then_it_reports_those_rows(
    test_case: RaisedAfterCommitTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    for name, text in test_case.landed:
        land_file(root=tmp_path, name=name, text=text)
    loaded: Any = load_node_module.run_load

    def raising_after_load(**arguments: Any) -> Any:
        _ = loaded(**arguments)
        raise RuntimeError("connection lost after the commit")

    monkeypatch.setattr(load_node_module, "run_load", raising_after_load)

    run: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT status, metadata_json_b64 FROM raw._sqlbuild_node_results "
        "WHERE node_type = 'load'",
    )

    assert run.exit_code == 1, run.output
    assert [
        (status, json.loads(base64.b64decode(metadata))["rows_loaded"]) for status, metadata in rows
    ] == [("failed", test_case.expected_rows_loaded)], run.output


@pytest.mark.parametrize(
    "test_case",
    [
        TableReadersTestCase(
            description="a table's reader starts before its load ends and builds when it fails",
            args=("--concurrency", "2"),
            reader_wait_seconds=20.0,
            expected_started_early=True,
        ),
        TableReadersTestCase(
            description="one node at a time, a table's reader still builds when its load fails",
            args=("--concurrency", "1"),
            reader_wait_seconds=0.0,
            expected_started_early=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_failing_after_its_table_loaded_when_building_then_the_tables_reader_builds(
    test_case: TableReadersTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    land_file(root=tmp_path, name="a.csv", text="id,name\n1,a\n")
    reader_started: threading.Event = threading.Event()
    started_early: list[bool] = []
    loaded: Any = load_node_module.run_load
    built: Any = build_scheduler_module.BuildScheduler._execute_model_node

    def raising_after_load(**arguments: Any) -> Any:
        _ = loaded(**arguments)
        started_early.append(reader_started.wait(timeout=test_case.reader_wait_seconds))
        raise RuntimeError("connection lost after the commit")

    def reader(self: Any, **arguments: Any) -> Any:
        reader_started.set()
        return built(self, **arguments)

    monkeypatch.setattr(load_node_module, "run_load", raising_after_load)
    monkeypatch.setattr(build_scheduler_module.BuildScheduler, "_execute_model_node", reader)

    run: CliRun = run_sqb(project_dir=project_dir, args=("build", *test_case.args), capsys=capsys)
    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id, name FROM dev.order_names ORDER BY id"
    )
    results: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT node_name, status FROM raw._sqlbuild_node_results WHERE node_type = 'load'",
    )

    assert run.exit_code == 1, run.output
    assert started_early == [test_case.expected_started_early], run.output
    assert rows == [(1, "a")], run.output
    assert results == [("shop", "failed")], run.output


@pytest.mark.parametrize(
    "test_case",
    [
        CancelledPlanTestCase(
            description="a plan that fails once the build is cancelled reports its table cancelled, not the failure",
            expected_fragment="not started: the load was cancelled",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_cancelled_as_a_load_plans_when_building_then_its_table_reads_as_cancelled(
    test_case: CancelledPlanTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    # A row with an extra field fails the plan, as a source read the cancel stopped would.
    land_file(root=tmp_path, name="a.csv", text="id,name\n1,a,extra\n")
    planned: Any = run_load_module.run_sqlload_project

    def cancelled(**kwargs: Any) -> str:
        running_steps.cancel()
        deadline: float = time.monotonic() + 5
        while not kwargs["hooks"][2].cancelled and time.monotonic() < deadline:
            time.sleep(0.01)
        return planned(**kwargs)

    monkeypatch.setattr(run_load_module, "run_sqlload_project", cancelled)

    run: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)

    assert (run.exit_code != 0, test_case.expected_fragment in run.output) == (True, True), (
        run.output
    )


@pytest.mark.parametrize(
    "test_case",
    [
        InterruptedLoadTestCase(
            description="one node at a time, no reader starts after the interrupt",
            expected_readers=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_ctrl_c_after_a_load_finished_its_table_when_building_then_its_reader_never_starts(
    test_case: InterruptedLoadTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_SOURCES, models={"order_names": _ORDER_NAMES}
    )
    land_file(root=tmp_path, name="a.csv", text="id,name\n1,a\n")
    readers: list[str] = []
    loaded: Any = load_node_module.run_load
    built: Any = build_scheduler_module.BuildScheduler._execute_model_node

    def interrupted_after_load(**arguments: Any) -> Any:
        _ = loaded(**arguments)
        raise KeyboardInterrupt

    def reader(self: Any, **arguments: Any) -> Any:
        readers.append("order_names")
        return built(self, **arguments)

    monkeypatch.setattr(load_node_module, "run_load", interrupted_after_load)
    monkeypatch.setattr(build_scheduler_module.BuildScheduler, "_execute_model_node", reader)

    with pytest.raises(KeyboardInterrupt):
        _ = run_cli(
            ["--project-dir", str(project_dir), "--no-color", "build", "--concurrency", "1"]
        )

    assert tuple(readers) == test_case.expected_readers


@pytest.mark.parametrize(
    "test_case",
    [
        RoundTripLoadTestCase(
            description="a producer publishing the export: each build loads the file it just wrote",
            depends_on="[asset:publish_orders]",
            producers=_PUBLISH,
            runs=((42, "export_orders.py"), (43, "export_orders.py")),
            expected_outcomes=((True, ((42,),), 1), (True, ((43,),), 2)),
        ),
        RoundTripLoadTestCase(
            description="an exporter the load depends on directly: each build loads its new file",
            depends_on="[asset:export_orders]",
            producers=(),
            runs=((42, "export_ready_orders.py"), (43, "export_ready_orders.py")),
            expected_outcomes=((True, ((42,),), 1), (True, ((43,),), 2)),
        ),
        RoundTripLoadTestCase(
            description="a failed export leaves the old file unread: no load and no new summary",
            depends_on="[asset:publish_orders]",
            producers=_PUBLISH,
            runs=((42, "export_orders.py"), (43, "failing_export_orders.py")),
            expected_outcomes=((True, ((42,),), 1), (False, ((42,),), 1)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_fed_by_python_reading_sql_when_building_then_it_loads_what_that_python_wrote(
    test_case: RoundTripLoadTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = round_trip_project(
        root=tmp_path, depends_on=test_case.depends_on, producers=test_case.producers
    )
    outcomes: list[tuple[bool, tuple[tuple[Any, ...], ...], int]] = []
    outputs: list[str] = []
    for order_id, export in test_case.runs:
        prepared_orders(project_dir=project_dir, order_id=order_id, export=export)
        run: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
        outputs.append(run.output)
        rows: list[tuple[Any, ...]] = query(
            project_dir=project_dir, sql="SELECT id FROM dev.order_summary"
        )
        loaded: list[tuple[Any, ...]] = query(
            project_dir=project_dir,
            sql=(
                "SELECT count(*) FROM raw._sqlbuild_node_results "
                "WHERE node_type = 'load' AND status = 'success'"
            ),
        )
        outcomes.append((run.exit_code == 0, tuple(rows), loaded[0][0]))

    assert tuple(outcomes) == test_case.expected_outcomes, outputs


@pytest.mark.parametrize(
    "test_case",
    [
        RoundTripSelectionTestCase(
            description="the load alone runs only the load, on the file already there",
            args=("build", "--select", "load:landed"),
            expected_summary="PASS=1  WARN=0  FAIL=0  SKIP=0  TOTAL=1",
            expected_rows=((42,),),
        ),
        RoundTripSelectionTestCase(
            description="the summary's upstream runs the SQL, both producers and the load first",
            args=("build", "--select", "+order_summary"),
            expected_summary="PASS=5  WARN=0  FAIL=0  SKIP=0  TOTAL=5",
            expected_rows=((43,),),
        ),
        RoundTripSelectionTestCase(
            description="the prepared model's downstream runs everything after it",
            args=("build", "--select", "prepare_orders+"),
            expected_summary="PASS=5  WARN=0  FAIL=0  SKIP=0  TOTAL=5",
            expected_rows=((43,),),
        ),
        RoundTripSelectionTestCase(
            description="excluding the publisher loads the file the last build published",
            args=("build", "--select", "+order_summary", "--exclude", "publish_orders"),
            expected_summary="PASS=4  WARN=0  FAIL=0  SKIP=0  TOTAL=4",
            expected_rows=((42,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_fed_by_python_reading_sql_when_selecting_then_the_selection_decides_what_runs(
    test_case: RoundTripSelectionTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = round_trip_project(
        root=tmp_path, depends_on="[asset:publish_orders]", producers=_PUBLISH
    )
    prepared_orders(project_dir=project_dir, order_id=42, export="export_orders.py")
    first: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
    prepared_orders(project_dir=project_dir, order_id=43, export="export_orders.py")

    run: CliRun = run_sqb(project_dir=project_dir, args=test_case.args, capsys=capsys)
    rows: list[tuple[Any, ...]] = query(
        project_dir=project_dir, sql="SELECT id FROM dev.order_summary"
    )

    assert first.exit_code == 0, first.output
    assert (test_case.expected_summary in run.output, tuple(rows)) == (
        True,
        test_case.expected_rows,
    ), run.output


@pytest.mark.parametrize(
    "test_case",
    [
        RoundTripPlanTestCase(
            description="an asset publishing the export",
            depends_on="[asset:publish_orders]",
            producers=_PUBLISH,
            export="export_orders.py",
            builds_first=0,
            args=_PLAN,
            expected_listed_later=True,
        ),
        RoundTripPlanTestCase(
            description="a round-trip loader after the export",
            depends_on="[loader:ready_orders]",
            producers=_READY_ORDERS,
            export="export_ready_orders.py",
            builds_first=0,
            args=_PLAN,
            expected_listed_later=True,
        ),
        RoundTripPlanTestCase(
            description="a round-trip loader with the export left out of the plan",
            depends_on="[loader:ready_orders]",
            producers=_READY_ORDERS,
            export="export_ready_orders.py",
            builds_first=1,
            args=(*_PLAN, "--exclude", "export_orders"),
            expected_listed_later=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_fed_by_python_reading_sql_when_planning_an_empty_landing_then_it_lists_later(
    test_case: RoundTripPlanTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = round_trip_project(
        root=tmp_path, depends_on=test_case.depends_on, producers=test_case.producers
    )
    prepared_orders(project_dir=project_dir, order_id=42, export=test_case.export)
    builds: list[CliRun] = [
        run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
        for _ in range(test_case.builds_first)
    ]

    run: CliRun = run_sqb(project_dir=project_dir, args=test_case.args, capsys=capsys)

    assert [build.exit_code for build in builds] == [0] * test_case.builds_first
    assert (run.exit_code, LOAD_LISTED_LATER in run.output) == (
        0,
        test_case.expected_listed_later,
    ), run.output


@pytest.mark.parametrize(
    "test_case",
    [
        TypeChangeRebuildTestCase(
            description="the plan refuses the rebuild and names the flag",
            args=("plan", "--select", "load:shop"),
            expected_exit_code=1,
            expected_fragment="--allow-type-change-rebuild",
            expected_table=("JSON", 1),
        ),
        TypeChangeRebuildTestCase(
            description="the plan with the flag plans the rebuild and names its statement",
            args=("plan", "--allow-type-change-rebuild", "--select", "load:shop"),
            expected_exit_code=0,
            expected_fragment=(
                'rebuild  payload json -> native("VARIANT") (VARIANT): '
                'ALTER TABLE "raw"."shop__orders" ALTER COLUMN "payload" TYPE VARIANT'
            ),
            expected_table=("JSON", 1),
        ),
        TypeChangeRebuildTestCase(
            description="the build refuses the rebuild, names the flag and keeps the table",
            args=("build",),
            expected_exit_code=1,
            expected_fragment="pass --allow-type-change-rebuild to allow the table rebuild",
            expected_table=("JSON", 1),
        ),
        TypeChangeRebuildTestCase(
            description="the build with the flag rebuilds the table and keeps its rows",
            args=("build", "--allow-type-change-rebuild"),
            expected_exit_code=0,
            expected_fragment="rows=1",
            expected_table=("VARIANT", 2),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loaded_column_turning_variant_when_running_then_only_the_flag_rebuilds_it(
    test_case: TypeChangeRebuildTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path, sources_yml=_TYPED_LOAD.format(payload="JSON"), models={}
    )
    land_file(root=tmp_path, name="1.csv", text='id,payload\n1,"{""a"": 1}"\n')
    first: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
    assert first.exit_code == 0, first.output
    (project_dir / "sql" / "sources" / "shop.yml").write_text(
        _TYPED_LOAD.format(payload="'native(\"VARIANT\")'")
    )
    land_file(root=tmp_path, name="2.csv", text='id,payload\n2,"{""a"": 2}"\n')

    run: CliRun = run_sqb(project_dir=project_dir, args=test_case.args, capsys=capsys)
    table: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT (SELECT data_type FROM information_schema.columns WHERE table_schema = 'raw' "
        "AND table_name = 'shop__orders' AND column_name = 'payload'), "
        "(SELECT count(*) FROM raw.shop__orders)",
    )

    assert run.exit_code == test_case.expected_exit_code, run.output
    assert test_case.expected_fragment in run.output, run.output
    assert table == [test_case.expected_table], run.output


@pytest.mark.parametrize(
    "test_case",
    [
        TypeChangeRebuildTestCase(
            description="an @loader's build refuses the rebuild, names the flag and keeps the table",
            args=("build",),
            expected_exit_code=1,
            expected_fragment="pass --allow-type-change-rebuild to allow the table rebuild",
            expected_table=("JSON", 1),
        ),
        TypeChangeRebuildTestCase(
            description="an @loader's build with the flag rebuilds the table and keeps its rows",
            args=("build", "--allow-type-change-rebuild"),
            expected_exit_code=0,
            expected_fragment="rows=1",
            expected_table=("VARIANT", 2),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_column_turning_variant_when_building_then_only_the_flag_rebuilds_it(
    test_case: TypeChangeRebuildTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=managed_source(
            "raw_events",
            "    columns:\n      - name: id\n        type: BIGINT\n"
            "      - name: payload\n        type: 'native(\"VARIANT\")'\n",
        ),
        models={},
        files=(loader_file("raw_events", [{"id": 2, "payload": '{"a": 2}'}]),),
    )
    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(project_dir / DATABASE_FILE))
    try:
        connection.execute(
            "CREATE SCHEMA raw; CREATE TABLE raw.raw_events (id BIGINT, payload JSON); "
            """INSERT INTO raw.raw_events VALUES (1, '{"a": 1}')"""
        )
    finally:
        connection.close()

    run: CliRun = run_sqb(project_dir=project_dir, args=test_case.args, capsys=capsys)
    table: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT (SELECT data_type FROM information_schema.columns WHERE table_schema = 'raw' "
        "AND table_name = 'raw_events' AND column_name = 'payload'), "
        "(SELECT count(*) FROM raw.raw_events)",
    )

    assert run.exit_code == test_case.expected_exit_code, run.output
    assert test_case.expected_fragment in run.output, run.output
    assert table == [test_case.expected_table], run.output


@pytest.mark.parametrize(
    "test_case",
    [
        WidenedLoaderTestCase(
            description="an @loader never widens a column by default",
            project_settings="",
            loader_keywords="",
            expected_exit_code=1,
            expected_fragment="or set auto_widen = true",
            expected_table=("BOOLEAN", 1),
        ),
        WidenedLoaderTestCase(
            description="the project's auto_widen lets an @loader widen the column it infers",
            project_settings="auto_widen = true\n",
            loader_keywords="",
            expected_exit_code=0,
            expected_fragment="rows=1",
            expected_table=("BIGINT", 2),
        ),
        WidenedLoaderTestCase(
            description="an @loader's own auto_widen=False wins over the project's",
            project_settings="auto_widen = true\n",
            loader_keywords=", auto_widen=False",
            expected_exit_code=1,
            expected_fragment="or set auto_widen = true",
            expected_table=("BOOLEAN", 1),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_column_outgrowing_its_type_when_building_then_only_auto_widen_widens_it(
    test_case: WidenedLoaderTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=managed_source("raw_flags"),
        models={},
        files=(
            (
                "python/nodes/loaders/raw_flags/loader.py",
                "from sqlbuild.loaders import loader\n\n\n"
                f"@loader(write_strategy='append'{test_case.loader_keywords})\n"
                "def raw_flags(ctx):\n"
                '    """Flags that became counts."""\n'
                "    return [{'id': 2, 'flag': 3}]\n",
            ),
        ),
    )
    project_file: Path = project_dir / "sqlbuild_project.toml"
    project_file.write_text(
        project_file.read_text() + f"\n[settings]\n{test_case.project_settings}"
    )
    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(project_dir / DATABASE_FILE))
    try:
        connection.execute(
            "CREATE SCHEMA raw; CREATE TABLE raw.raw_flags (id BIGINT, flag BOOLEAN); "
            "INSERT INTO raw.raw_flags VALUES (1, true)"
        )
    finally:
        connection.close()

    run: CliRun = run_sqb(project_dir=project_dir, args=("build",), capsys=capsys)
    table: list[tuple[Any, ...]] = query(
        project_dir=project_dir,
        sql="SELECT (SELECT data_type FROM information_schema.columns WHERE table_schema = 'raw' "
        "AND table_name = 'raw_flags' AND column_name = 'flag'), "
        "(SELECT count(*) FROM raw.raw_flags)",
    )

    assert run.exit_code == test_case.expected_exit_code, run.output
    assert test_case.expected_fragment in run.output, run.output
    assert table == [test_case.expected_table], run.output
