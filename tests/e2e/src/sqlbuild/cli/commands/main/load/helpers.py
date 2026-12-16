"""Helpers for source loader e2e tests."""

from __future__ import annotations

import json
import sqlite3
import subprocess
import threading
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import ClassVar, cast

from tests.e2e.src.sqlbuild.cli.commands.main.load._test_types import (
    SourceOnlyIngressDependencyE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files


def assert_source_only_ingress_dependency_case(
    *, tmp_path: Path, test_case: SourceOnlyIngressDependencyE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files={
            **build_schema_behavior_project_files(
                source_yaml=(
                    "sources:\n  - name: raw_events\n    description: Test source raw_events.\n"
                    "    managed: true\n"
                ),
                node_files={
                    "python/nodes/loaders/source_rows/fetch_events/loader.py": (
                        "from sqlbuild.loaders import loader\n"
                        "from python.nodes.tasks.prepare.asset import prepare_events\n"
                        "\n"
                        "\n"
                        "@loader(depends_on=[prepare_events], write_strategy='replace', columns=[\n"
                        "    {'name': 'event_id', 'type': 'BIGINT'},\n"
                        "    {'name': 'load_seq', 'type': 'BIGINT'},\n"
                        "])\n"
                        "def fetch_events(ctx):\n"
                        "    '''Test loader fetch_events.'''\n"
                        "    return [\n"
                        "        {'event_id': 1, 'load_seq': 1},\n"
                        "        {'event_id': 2, 'load_seq': 1},\n"
                        "    ]\n"
                    ),
                    "python/nodes/loaders/source_rows/raw_events/loader.py": (
                        "from sqlbuild.loaders import loader\n"
                        "from python.nodes.tasks.prepare.asset import prepare_events\n"
                        "from python.nodes.loaders.source_rows.fetch_events.loader "
                        "import fetch_events\n"
                        "\n"
                        "\n"
                        "@loader(depends_on=[fetch_events])\n"
                        "def raw_events(ctx):\n"
                        "    '''Test loader raw_events.'''\n"
                        "    events = ctx.loader(fetch_events)\n"
                        "    ctx.execute_sql(f'CREATE OR REPLACE TABLE "
                        "{ctx.destination} AS SELECT event_id FROM {events.destination}')\n"
                    ),
                    "python/nodes/loaders/source_rows/__init__.py": (
                        "from .fetch_events.loader import fetch_events\n"
                        "from .raw_events.loader import raw_events\n"
                    ),
                },
            ),
            "python/nodes/tasks/prepare/asset.py": (
                "from pathlib import Path\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def prepare_events(ctx):\n"
                "    '''Test task prepare_events.'''\n"
                "    Path(__file__).parents[4].joinpath('prepared.txt').write_text('prepared')\n"
                "    return ctx.result()\n"
            ),
        },
    )
    setup_strategy: Callable[..., None] = {
        False: _skip_source_only_setup,
        True: _run_source_only_setup,
    }[test_case.setup_command is not None]
    setup_strategy(
        project_dir=project_dir,
        setup_command=test_case.setup_command,
    )
    db_path: Path = project_dir / "source_loader_schema_behavior.duckdb"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_return_code, result.stdout + result.stderr
    combined_output: str = result.stdout + result.stderr
    error_strategy: Callable[..., None] = {
        False: _skip_expected_error_assertion,
        True: _assert_expected_error,
    }[test_case.expected_error_fragment is not None]
    error_strategy(
        combined_output=combined_output,
        expected_error_fragment=test_case.expected_error_fragment,
    )
    fragment: str
    for fragment in test_case.expected_stdout_fragments:
        assert fragment in result.stdout
    result_strategy: Callable[..., None] = {
        False: _assert_successful_source_only_result,
        True: _skip_successful_source_only_assertions,
    }[test_case.expected_return_code != 0]
    result_strategy(
        project_dir=project_dir,
        db_path=db_path,
        result=result,
        test_case=test_case,
    )


def _skip_source_only_setup(**_kwargs: object) -> None:
    return


def _run_source_only_setup(*, project_dir: Path, setup_command: tuple[str, ...] | None) -> None:
    setup_result: subprocess.CompletedProcess[str] = run_sqb(
        command=cast(tuple[str, ...], setup_command),
        project_dir=project_dir,
    )
    assert setup_result.returncode == 0, setup_result.stdout + setup_result.stderr


def _skip_expected_error_assertion(**_kwargs: object) -> None:
    return


def _assert_expected_error(*, combined_output: str, expected_error_fragment: str | None) -> None:
    assert cast(str, expected_error_fragment) in combined_output


def _skip_successful_source_only_assertions(**_kwargs: object) -> None:
    return


def _assert_successful_source_only_result(
    *,
    project_dir: Path,
    db_path: Path,
    result: subprocess.CompletedProcess[str],
    test_case: SourceOnlyIngressDependencyE2ETestCase,
) -> None:
    assert ("loader    fetch_events" in result.stdout) is (
        "loader    fetch_events" in test_case.expected_stdout_fragments
    )
    intermediate_rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT event_id, load_seq FROM __loader__fetch_events ORDER BY event_id",
    )
    terminal_rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT event_id FROM raw_events ORDER BY event_id",
    )
    assert tuple(intermediate_rows) == test_case.expected_intermediate_rows
    assert tuple(terminal_rows) == test_case.expected_terminal_rows
    assert (project_dir / "prepared.txt").exists() is test_case.expected_marker_exists


def build_schema_behavior_project_files(
    *, source_yaml: str, node_files: dict[str, str]
) -> dict[str, str]:
    return {
        "sqlbuild_project.toml": (
            'name = "source_loader_schema_behavior"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "source_loader_schema_behavior.duckdb"\n'
        ),
        "sql/sources/raw.yml": source_yaml,
        **node_files,
    }


def write_sqlite_orders_source_database(db_path: Path) -> None:
    connection: sqlite3.Connection = sqlite3.connect(str(db_path))
    try:
        connection.execute("CREATE TABLE orders (order_id INTEGER, amount INTEGER)")
        connection.execute("INSERT INTO orders VALUES (1, 10), (2, 20), (3, 30)")
        connection.commit()
    finally:
        connection.close()


_ORDERS_PAYLOAD: bytes = json.dumps(
    [
        {"order_id": 1, "amount": 10},
        {"order_id": 2, "amount": 20},
        {"order_id": 3, "amount": 30},
    ]
).encode("utf-8")


class _OrdersHandler(BaseHTTPRequestHandler):
    responses: ClassVar[dict[str, tuple[int, tuple[tuple[str, str], ...], bytes]]] = {
        "/orders": (
            200,
            (
                ("Content-Type", "application/json"),
                ("Content-Length", str(len(_ORDERS_PAYLOAD))),
            ),
            _ORDERS_PAYLOAD,
        )
    }
    not_found_response: ClassVar[tuple[int, tuple[tuple[str, str], ...], bytes]] = (404, (), b"")

    def do_GET(self) -> None:
        status, headers, payload = self.responses.get(self.path, self.not_found_response)
        self.send_response(status)
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, format: str, *args: object) -> None:
        return None


@contextmanager
def serve_orders_api() -> Iterator[str]:

    server: ThreadingHTTPServer = ThreadingHTTPServer(("127.0.0.1", 0), _OrdersHandler)
    thread: threading.Thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        host, port = cast(tuple[str, int], server.server_address)
        yield f"http://{host}:{port}"
    finally:
        server.shutdown()
        server.server_close()


def build_loader_waffle_shop_project_files(*, project_toml: str | None = None) -> dict[str, str]:
    """Build a compact project that stresses chained source loaders and models."""

    return {
        "sqlbuild_project.toml": project_toml
        or (
            'name = "loader_waffle_shop"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "loader_waffle_shop.duckdb"\n\n'
            "[defaults]\n"
            'materialized = "table"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    managed: true\n"
            "    columns:\n"
            "      - name: order_id\n"
            "        type: BIGINT\n"
            "      - name: customer_id\n"
            "        type: BIGINT\n"
            "      - name: waffle_type\n"
            "        type: TEXT\n"
            "      - name: quantity\n"
            "        type: BIGINT\n"
            "      - name: price_cents\n"
            "        type: BIGINT\n"
            "      - name: load_seq\n"
            "        type: BIGINT\n"
            "  - name: raw_customers\n    description: Test source raw_customers.\n"
            "    managed: true\n"
            "    columns:\n"
            "      - name: customer_id\n"
            "        type: BIGINT\n"
            "      - name: plan_name\n"
            "        type: TEXT\n"
            "      - name: load_seq\n"
            "        type: BIGINT\n"
        ),
        "python/nodes/loaders/waffle_loaders/fetch_order_events/loader.py": (
            "from sqlbuild.loaders import loader\n"
            "\n"
            "\n"
            "@loader(write_strategy='append', cursor_column='load_seq', columns=[\n"
            "    {'name': 'order_id', 'type': 'BIGINT'},\n"
            "    {'name': 'customer_id', 'type': 'BIGINT'},\n"
            "    {'name': 'waffle_type', 'type': 'TEXT'},\n"
            "    {'name': 'quantity', 'type': 'BIGINT'},\n"
            "    {'name': 'load_seq', 'type': 'BIGINT'},\n"
            "])\n"
            "def fetch_order_events(ctx):\n"
            "    '''Test loader fetch_order_events.'''\n"
            "    if ctx.cursor_value is None:\n"
            "        next_seq = 1\n"
            "    else:\n"
            "        next_seq = ctx.cursor_value + 1\n"
            "    first_order = (next_seq - 1) * 2 + 1\n"
            "    return [\n"
            "        {\n"
            "            'order_id': first_order,\n"
            "            'customer_id': 1 if next_seq == 1 else 3,\n"
            "            'waffle_type': 'classic',\n"
            "            'quantity': next_seq,\n"
            "            'load_seq': next_seq,\n"
            "        },\n"
            "        {\n"
            "            'order_id': first_order + 1,\n"
            "            'customer_id': 2,\n"
            "            'waffle_type': 'blueberry',\n"
            "            'quantity': next_seq + 1,\n"
            "            'load_seq': next_seq,\n"
            "        },\n"
            "    ]\n"
        ),
        "python/nodes/loaders/waffle_loaders/fetch_customers/loader.py": (
            "from sqlbuild.loaders import loader\n"
            "\n"
            "\n"
            "@loader(\n"
            "    write_strategy='merge',\n"
            "    unique_key='customer_id',\n"
            "    cursor_column='load_seq',\n"
            "    columns=[\n"
            "    {'name': 'customer_id', 'type': 'BIGINT'},\n"
            "    {'name': 'plan_name', 'type': 'TEXT'},\n"
            "    {'name': 'load_seq', 'type': 'BIGINT'},\n"
            "])\n"
            "def fetch_customers(ctx):\n"
            "    '''Test loader fetch_customers.'''\n"
            "    if ctx.cursor_value is None:\n"
            "        return [\n"
            "            {'customer_id': 1, 'plan_name': 'basic', 'load_seq': 1},\n"
            "            {'customer_id': 2, 'plan_name': 'plus', 'load_seq': 1},\n"
            "        ]\n"
            "    return [\n"
            "        {'customer_id': 1, 'plan_name': 'pro', 'load_seq': 2},\n"
            "        {'customer_id': 3, 'plan_name': 'enterprise', 'load_seq': 2},\n"
            "    ]\n"
        ),
        "python/nodes/loaders/waffle_loaders/fetch_prices/loader.py": (
            "from sqlbuild.loaders import loader\n"
            "\n"
            "\n"
            "@loader(write_strategy='delete_insert', cursor_column='load_seq', columns=[\n"
            "    {'name': 'waffle_type', 'type': 'TEXT'},\n"
            "    {'name': 'price_cents', 'type': 'BIGINT'},\n"
            "    {'name': 'load_seq', 'type': 'BIGINT'},\n"
            "])\n"
            "def fetch_prices(ctx):\n"
            "    '''Test loader fetch_prices.'''\n"
            "    classic_price = 600 if ctx.cursor_value is None else 650\n"
            "    return [\n"
            "        {'waffle_type': 'classic', 'price_cents': classic_price, 'load_seq': 1},\n"
            "        {'waffle_type': 'blueberry', 'price_cents': 750, 'load_seq': 1},\n"
            "    ]\n"
        ),
        "python/nodes/loaders/waffle_loaders/raw_orders/loader.py": (
            "from sqlbuild.loaders import loader\n"
            "from python.nodes.loaders.waffle_loaders.fetch_order_events.loader "
            "import fetch_order_events\n"
            "from python.nodes.loaders.waffle_loaders.fetch_prices.loader import fetch_prices\n"
            "\n"
            "\n"
            "@loader(write_strategy='replace', depends_on=[fetch_order_events, fetch_prices])\n"
            "def raw_orders(ctx):\n"
            "    '''Test loader raw_orders.'''\n"
            "    events = ctx.loader(fetch_order_events)\n"
            "    prices = ctx.loader(fetch_prices)\n"
            "    cursor = ctx.query(\n"
            "        f'SELECT e.order_id, e.customer_id, e.waffle_type, e.quantity, '\n"
            "        f'p.price_cents, e.load_seq FROM {events.destination} e '\n"
            "        f'JOIN {prices.destination} p ON e.waffle_type = p.waffle_type '\n"
            "        f'ORDER BY e.order_id'\n"
            "    )\n"
            "    return [\n"
            "        {\n"
            "            'order_id': row[0],\n"
            "            'customer_id': row[1],\n"
            "            'waffle_type': row[2],\n"
            "            'quantity': row[3],\n"
            "            'price_cents': row[4],\n"
            "            'load_seq': row[5],\n"
            "        }\n"
            "        for row in cursor.fetchall()\n"
            "    ]\n"
        ),
        "python/nodes/loaders/waffle_loaders/raw_customers/loader.py": (
            "from sqlbuild.loaders import loader\n"
            "from python.nodes.loaders.waffle_loaders.fetch_customers.loader "
            "import fetch_customers\n"
            "\n"
            "\n"
            "@loader(write_strategy='replace', depends_on=[fetch_customers])\n"
            "def raw_customers(ctx):\n"
            "    '''Test loader raw_customers.'''\n"
            "    customers = ctx.loader(fetch_customers)\n"
            "    cursor = ctx.query(\n"
            "        f'SELECT customer_id, plan_name, load_seq FROM {customers.destination} '\n"
            "        f'ORDER BY customer_id'\n"
            "    )\n"
            "    return [\n"
            "        {'customer_id': row[0], 'plan_name': row[1], 'load_seq': row[2]}\n"
            "        for row in cursor.fetchall()\n"
            "    ]\n"
        ),
        "python/nodes/loaders/waffle_loaders/__init__.py": (
            "from .fetch_order_events.loader import fetch_order_events\n"
            "from .fetch_customers.loader import fetch_customers\n"
            "from .fetch_prices.loader import fetch_prices\n"
            "from .raw_orders.loader import raw_orders\n"
            "from .raw_customers.loader import raw_customers\n"
        ),
        "sql/models/fact_waffle_orders.sql": (
            "MODEL (description 'Test model fact_waffle_orders.', materialized table);\n\n"
            "SELECT\n"
            "  o.order_id,\n"
            "  o.customer_id,\n"
            "  c.plan_name,\n"
            "  o.waffle_type,\n"
            "  o.quantity,\n"
            "  o.price_cents,\n"
            "  o.quantity * o.price_cents AS revenue_cents,\n"
            "  o.load_seq\n"
            'FROM __source("raw_orders") o\n'
            'LEFT JOIN __source("raw_customers") c ON o.customer_id = c.customer_id\n'
        ),
        "sql/models/customer_revenue.sql": (
            "MODEL (description 'Test model customer_revenue.', materialized table);\n\n"
            "SELECT\n"
            "  customer_id,\n"
            "  COALESCE(plan_name, 'unknown') AS plan_name,\n"
            "  SUM(revenue_cents) AS revenue_cents,\n"
            "  COUNT(*) AS order_count\n"
            'FROM __ref("fact_waffle_orders")\n'
            "GROUP BY customer_id, COALESCE(plan_name, 'unknown')\n"
        ),
    }


def rows_loader(rows: str) -> str:
    """A loader module whose `raw_events` loader returns the Python literal `rows`."""

    return (
        "from sqlbuild.loaders import loader\n\n"
        "@loader(write_strategy='replace')\n"
        "def raw_events(ctx):\n"
        "    '''Test loader raw_events.'''\n"
        f"    return {rows}\n"
    )


def build_native_column_project_files(
    *, columns: tuple[tuple[str, str], ...], loader: str
) -> dict[str, str]:
    """The loader module `loader`, filling `raw_events`, whose sources file declares `columns` as
    `(name, type)`."""

    declared: str = "".join(
        f"      - name: {name}\n        type: {column_type}\n" for name, column_type in columns
    )
    return build_schema_behavior_project_files(
        source_yaml=(
            "sources:\n"
            "  - name: raw_events\n"
            "    description: Events with warehouse-native column types.\n"
            "    managed: true\n"
            "    columns:\n" + declared
        ),
        node_files=node_module_files("python/nodes/loaders/raw_events.py", loader),
    )


_SELF_MANAGED_CURSOR_LOADER: str = '''from sqlbuild.loaders import loader


@loader(cursor_column="{column}"{options})
def raw_events(ctx):
    """Events the loader writes itself, with the window each load saw."""
    ctx.execute_sql(
        f"CREATE TABLE IF NOT EXISTS {{ctx.destination}} "
        '("{column}" BIGINT, seen_start VARCHAR, seen_end VARCHAR)'
    )
    ctx.execute_sql(
        f'INSERT INTO {{ctx.destination}} SELECT COALESCE(MAX("{column}"), 0) + 1, '
        f"'{{ctx.cursor_value}}', '{{ctx.cursor_end}}' FROM {{ctx.destination}}"
    )
'''
_ROUND_TRIP_LOADER: str = '''from sqlbuild.loaders import loader

from ...assets.fetch_scores.asset import fetch_scores


@loader(write_strategy="replace", depends_on=[fetch_scores])
def raw_scores(ctx):
    """Scores read after an asset that reads a model, so it loads in the SQL stage."""
    return [{"order_id": 1, "score": 10}]
'''
_FETCH_SCORES_ASSET: str = '''from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("orders"))
def fetch_scores(ctx):
    """Scores fetched for the orders model."""
    return ctx.result(payload={"scores": [[1, 10]]})
'''


def build_self_managed_cursor_project_files(*, cursor_column: str, options: str) -> dict[str, str]:
    """A self-managed loader with `cursor_column` and the `@loader` `options` that records its
    window, and a replace loader without one."""

    return build_schema_behavior_project_files(
        source_yaml=(
            "sources:\n"
            "  - name: raw_events\n    description: Events the loader writes itself.\n"
            "    managed: true\n"
            "  - name: raw_codes\n    description: Status codes.\n    managed: true\n"
        ),
        node_files={
            "python/nodes/loaders/raw_events/loader.py": _SELF_MANAGED_CURSOR_LOADER.format(
                column=cursor_column, options=options
            ),
            "python/nodes/loaders/raw_codes/loader.py": (
                "from sqlbuild.loaders import loader\n\n\n"
                "@loader(write_strategy='replace')\n"
                "def raw_codes(ctx):\n"
                "    '''Status codes.'''\n"
                "    return [{'code': 1}]\n"
            ),
            "python/nodes/loaders/__init__.py": (
                "from .raw_codes.loader import raw_codes\n"
                "from .raw_events.loader import raw_events\n"
            ),
        },
    )


def build_round_trip_cursor_project_files() -> dict[str, str]:
    """A self-managed cursor loader that loads first, and a loader without a cursor that loads in
    the SQL stage, after an asset that reads a model."""

    files: dict[str, str] = build_self_managed_cursor_project_files(
        cursor_column="load_seq", options=""
    )
    files["sqlbuild_project.toml"] += "\n[settings]\nallow_warehouse_round_trips = true\n"
    files["sql/sources/raw.yml"] = (
        "sources:\n"
        "  - name: raw_events\n    description: Events the loader writes itself.\n"
        "    managed: true\n"
        "  - name: raw_scores\n    description: Scores.\n    managed: true\n"
    )
    files["sql/models/orders.sql"] = (
        'MODEL (description "Orders.", materialized table);\n\nSELECT 1 AS order_id\n'
    )
    del files["python/nodes/loaders/raw_codes/loader.py"]
    files["python/nodes/loaders/raw_scores/loader.py"] = _ROUND_TRIP_LOADER
    files["python/nodes/loaders/__init__.py"] = (
        "from .raw_events.loader import raw_events\nfrom .raw_scores.loader import raw_scores\n"
    )
    files["python/nodes/assets/fetch_scores/asset.py"] = _FETCH_SCORES_ASSET
    files["python/nodes/assets/__init__.py"] = "from .fetch_scores.asset import fetch_scores\n"
    return files


LOADER_CALLS_FILE: str = "target/loader_calls.txt"
_CURSOR_BOUNDS_LOADER: str = '''import datetime
import decimal
import pathlib

from sqlbuild.loaders import loader

VALUES = {values}


@loader({options})
def {name}(ctx):
    """One sale per cursor value, marked with the load that read it."""
    with pathlib.Path(__file__).parents[4].joinpath("{calls}").open("a") as calls:
        calls.write(f"{{ctx.cursor_value!r}} {{ctx.cursor_end!r}}\\n")
    start, end = ctx.cursor_value, ctx.cursor_end
    return [
        {{"sale_key": value, "pass": "full" if end is None else "bounded"}}
        for value in VALUES
        if (start is None or value >= start) and (end is None or value < end)
    ]
'''


def declared_cursor_columns(*, cursor_type: str) -> str:
    """The cursor bounds source's `columns:` block, with cursor `sale_key` of `cursor_type`."""

    return (
        "    columns:\n"
        f"      - name: sale_key\n        type: {cursor_type}\n"
        "      - name: pass\n        type: TEXT\n"
    )


def build_cursor_bounds_project_files(*, columns: str, values: str) -> dict[str, str]:
    """A `delete_insert` loader on cursor `sale_key` over the Python list `values` that records
    each window it reads in `LOADER_CALLS_FILE`; its source declares the `columns:` block given."""

    return {
        "sqlbuild_project.toml": (
            'name = "cursor_bounds"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "cursor_bounds.duckdb"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_sales\n    description: Sales.\n    managed: true\n" + columns
        ),
        "python/nodes/loaders/__init__.py": "from .raw_sales.loader import raw_sales\n",
        "python/nodes/loaders/raw_sales/loader.py": _CURSOR_BOUNDS_LOADER.format(
            options='write_strategy="delete_insert", cursor_column="sale_key"',
            name="raw_sales",
            values=values,
            calls=LOADER_CALLS_FILE,
        ),
    }


_FROM_INTERMEDIATE_LOADER: str = """from sqlbuild.loaders import loader

from python.nodes.loaders.fetch_sales.loader import fetch_sales


@loader(depends_on=[fetch_sales], cursor_column="sale_key")
def raw_sales(ctx):
    \"\"\"The sales `fetch_sales` read.\"\"\"
    sales = ctx.loader(fetch_sales)
    ctx.execute_sql(
        f"CREATE OR REPLACE TABLE {ctx.destination} AS "
        f"SELECT sale_key, pass FROM {sales.destination}"
    )
"""


def build_intermediate_cursor_bounds_project_files(
    *, cursor_type: str, values: str
) -> dict[str, str]:
    """`build_cursor_bounds_project_files` with the recording loader moved to an intermediate
    `delete_insert` loader `fetch_sales` with cursor `sale_key` of `cursor_type`, which a
    self-managed `raw_sales` copies."""

    columns: str = (
        f'columns=[{{"name": "sale_key", "type": "{cursor_type}"}}, '
        '{"name": "pass", "type": "TEXT"}]'
    )
    return build_cursor_bounds_project_files(columns="", values=values) | {
        "python/nodes/loaders/__init__.py": (
            "from .fetch_sales.loader import fetch_sales\nfrom .raw_sales.loader import raw_sales\n"
        ),
        "python/nodes/loaders/fetch_sales/loader.py": _CURSOR_BOUNDS_LOADER.format(
            options=f'write_strategy="delete_insert", cursor_column="sale_key", {columns}',
            name="fetch_sales",
            values=values,
            calls=LOADER_CALLS_FILE,
        ),
        "python/nodes/loaders/raw_sales/loader.py": _FROM_INTERMEDIATE_LOADER,
    }


MIXED_CURSOR_EDGE_CASE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/loaders/mixed_cursor"


def build_mixed_cursor_project_files() -> dict[str, str]:
    """DuckShop's mixed cursor edge case: a `replace` loader without a cursor, a cursor
    `delete_insert` loader, and a daily `delete_insert` model over the first."""

    return {
        "sqlbuild_project.toml": (
            'name = "mixed_cursor"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "mixed_cursor.duckdb"\n'
        ),
        "sql/sources/raw.yml": (MIXED_CURSOR_EDGE_CASE / "sources.yml").read_text(),
        "sql/models/daily_orders.sql": (MIXED_CURSOR_EDGE_CASE / "daily_orders.sql").read_text(),
        **node_module_files(
            "python/nodes/loaders/raw_orders.py",
            (MIXED_CURSOR_EDGE_CASE / "raw_orders.py").read_text(),
        ),
        **node_module_files(
            "python/nodes/loaders/raw_payments.py",
            (MIXED_CURSOR_EDGE_CASE / "raw_payments.py").read_text(),
        ),
    }


def write_mixed_cursor_orders(*, orders_file: Path, order_ids: tuple[int, int, int]) -> None:
    """Export one order a day from 2026-01-01 to 2026-01-03 with `order_ids`, in day order."""

    orders: list[tuple[int, str]] = [
        (order_id, f"2026-01-0{day} 10:00:00") for day, order_id in enumerate(order_ids, start=1)
    ]
    orders_file.write_text(json.dumps(orders))


FAIL_MARKER_FILE: str = "target/fail_load"
_RERUN_LOADER: str = '''import pathlib

from sqlbuild.loaders import loader


@loader(write_strategy="delete_insert", cursor_column="sale_key")
def raw_sales(ctx):
    """Sales 1 to 6 in the window, recorded with the batch; fails while the marker exists."""
    root = pathlib.Path(__file__).parents[4]
    with root.joinpath("{calls}").open("a") as calls:
        calls.write(f"{{ctx.cursor_value!r}} {{ctx.cursor_end!r}} {{ctx.vars.get('batch')}}\\n")
    if root.joinpath("{marker}").exists():
        raise RuntimeError("the sales feed is down")
    start, end = ctx.cursor_value, ctx.cursor_end
    return [
        {{"sale_key": value, "pass": "full" if end is None else "bounded"}}
        for value in range(1, 7)
        if (start is None or value >= start) and (end is None or value < end)
    ]
'''


def build_rerun_load_project_files() -> dict[str, str]:
    """`build_cursor_bounds_project_files` with an integer cursor loader that records each call's
    window and `batch` variable in `LOADER_CALLS_FILE` and fails while `FAIL_MARKER_FILE` exists."""

    return build_cursor_bounds_project_files(
        columns=declared_cursor_columns(cursor_type="BIGINT"), values="[]"
    ) | {
        "sqlbuild_project.toml": (
            'name = "cursor_bounds"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "cursor_bounds.duckdb"\n\n[vars]\nbatch = "default"\n'
        ),
        "python/nodes/loaders/raw_sales/loader.py": _RERUN_LOADER.format(
            calls=LOADER_CALLS_FILE, marker=FAIL_MARKER_FILE
        ),
    }


def latest_recalled_run_id(project_dir: Path) -> str:
    """The run ID of the newest run in the project's local Recall history."""

    with sqlite3.connect(
        f"file:{project_dir / 'logs' / 'recall.sqlite3'}?mode=ro", uri=True
    ) as store:
        row: tuple[str] | None = store.execute(
            "SELECT run_id FROM recall_events WHERE run_id IS NOT NULL "
            "GROUP BY run_id ORDER BY MIN(occurred_at) DESC LIMIT 1"
        ).fetchone()
    assert row is not None
    return row[0]
