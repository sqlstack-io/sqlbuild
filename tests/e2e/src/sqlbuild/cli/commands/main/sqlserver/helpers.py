from __future__ import annotations

import json
import os
import runpy
import uuid
from pathlib import Path
from typing import Any

from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    WAFFLE_SHOP_DIR,
    prepare_waffle_shop,
    stringify_warehouse_rows,
)

_WAFFLE_LOADERS_FILE: str = "python/nodes/loaders/waffle_sources/loaders.py"

_TABLE_INDEX_BLOCKS: dict[str, str] = {
    "default": "",
    "heap": ",\n  sqlserver (index 'heap')",
    "clustered": ",\n  sqlserver (index [order_id])",
}
_TABLE_INDEX_MODEL_HEADERS: dict[str, str] = {
    "table": "materialized table",
    "merge": "materialized incremental,\n  incremental_strategy merge,\n  unique_key [order_id]",
    "append": "materialized incremental,\n  incremental_strategy append",
    "snapshot": (
        "materialized snapshot,\n  unique_key [order_id],\n  snapshot_strategy timestamp,\n"
        "  updated_at updated_at"
    ),
}


def build_unique_schema_name(*, prefix: str) -> str:
    suffix: str = uuid.uuid4().hex[:10]
    return f"{prefix}_{suffix}"


def build_sqlserver_config() -> dict[str, object]:
    return {
        "host": os.environ.get("SQLBUILD_SQLSERVER_HOST", "localhost"),
        "port": int(os.environ.get("SQLBUILD_SQLSERVER_PORT", "1433")),
        "database": os.environ.get("SQLBUILD_SQLSERVER_DATABASE", "tempdb"),
        "user": os.environ.get("SQLBUILD_SQLSERVER_USER", "sa"),
        "password": os.environ.get("SQLBUILD_SQLSERVER_PASSWORD", "Sqlbuild!2026"),
        "trust_server_certificate": True,
    }


def build_dbt_server() -> str:
    """dbt's ODBC driver resolves localhost to the machine's own address, so dbt dials loopback."""
    return os.environ.get("SQLBUILD_SQLSERVER_HOST", "127.0.0.1")


def build_sqlserver_project_toml(
    *, project_name: str, schema_name: str, config: dict[str, object]
) -> str:
    return (
        f'name = "{project_name}"\n'
        'adapter = "sqlserver"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        f'host = "{config["host"]}"\n'
        f"port = {config['port']}\n"
        f'database = "{config["database"]}"\n'
        f'user = "{config["user"]}"\n'
        "trust_server_certificate = true\n"
        f'password = "{config["password"]}"\n\n'
        "[targets.dev]\n"
        f'schema = "{schema_name}"\n'
        'defer_sources_to = "dev"\n\n'
        "[defaults]\n"
        'materialized = "table"\n'
    )


def relation_name(*, schema_name: str, name: str) -> str:
    return f"[{schema_name}].[{name}]"


def adapt_sqlserver_project_files(repo_files: dict[str, str]) -> dict[str, str]:
    return {path: adapt_sqlserver_sql(contents) for path, contents in repo_files.items()}


def adapt_sqlserver_sql(sql: str) -> str:
    return (
        sql.replace(" AS TIMESTAMP", " AS DATETIME2")
        .replace("type: TIMESTAMP", "type: DATETIME2")
        .replace("plan", "plan_name")
    )


def adapt_sqlserver_text_file(path: Path) -> None:
    path.write_text(adapt_sqlserver_sql(path.read_text(encoding="utf-8")), encoding="utf-8")


def ensure_sqlserver_schema_ready(*, schema_name: str, config: dict[str, object]) -> None:
    adapter: SqlServerAdapter = SqlServerAdapter()
    connection: Any = adapter.connect(config)
    try:
        adapter.execute(
            connection=connection, sql=f"CREATE SCHEMA {adapter.render_identifier(schema_name)}"
        )
    finally:
        adapter.close(connection)


def execute_sqlserver_sql(*, sql: str, config: dict[str, object]) -> None:
    adapter: SqlServerAdapter = SqlServerAdapter()
    connection: Any = adapter.connect(config)
    try:
        adapter.execute(connection=connection, sql=sql)
    finally:
        adapter.close(connection)


def create_sqlserver_database(*, collation: str, config: dict[str, object]) -> dict[str, object]:
    """Create an empty database with `collation`, and return `config` pointing at it."""

    database: str = build_unique_schema_name(prefix="sqb_collation")
    execute_sqlserver_sql(sql=f"CREATE DATABASE [{database}] COLLATE {collation}", config=config)
    return {**config, "database": database}


def drop_sqlserver_database(*, database: str, config: dict[str, object]) -> None:
    execute_sqlserver_sql(
        sql=(
            f"ALTER DATABASE [{database}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; "
            f"DROP DATABASE [{database}]"
        ),
        config=config,
    )


def cleanup_sqlserver_schema(*, schema_name: str, config: dict[str, object]) -> None:
    adapter: SqlServerAdapter = SqlServerAdapter()
    connection: Any = adapter.connect(config)
    escaped_schema_name: str = schema_name.replace("'", "''")
    try:
        adapter.execute(
            connection=connection,
            sql="DECLARE @sql NVARCHAR(MAX) = N''; "
            "SELECT @sql += N'DROP FUNCTION ' + QUOTENAME(s.name) "
            "+ N'.' + QUOTENAME(o.name) + N';' "
            "FROM sys.objects o JOIN sys.schemas s ON o.schema_id = s.schema_id "
            f"WHERE s.name = '{escaped_schema_name}' AND o.type IN ('FN', 'IF', 'TF'); "
            "EXEC sp_executesql @sql;",
        )
        adapter.execute(
            connection=connection,
            sql="DECLARE @sql NVARCHAR(MAX) = N''; "
            "SELECT @sql += N'DROP VIEW ' + QUOTENAME(s.name) + N'.' + QUOTENAME(v.name) + N';' "
            "FROM sys.views v JOIN sys.schemas s ON v.schema_id = s.schema_id "
            f"WHERE s.name = '{escaped_schema_name}'; "
            "EXEC sp_executesql @sql;",
        )
        adapter.execute(
            connection=connection,
            sql="DECLARE @sql NVARCHAR(MAX) = N''; "
            "SELECT @sql += N'DROP TABLE ' + QUOTENAME(s.name) + N'.' + QUOTENAME(t.name) + N';' "
            "FROM sys.tables t JOIN sys.schemas s ON t.schema_id = s.schema_id "
            f"WHERE s.name = '{escaped_schema_name}'; "
            "EXEC sp_executesql @sql;",
        )
        adapter.execute(
            connection=connection,
            sql=f"IF SCHEMA_ID(N'{escaped_schema_name}') IS NOT NULL "
            f"DROP SCHEMA {adapter.render_identifier(schema_name)}",
        )
    finally:
        adapter.close(connection)


def fetch_sqlserver_rows(*, sql: str, config: dict[str, object]) -> tuple[tuple[object, ...], ...]:
    adapter: SqlServerAdapter = SqlServerAdapter()
    connection: Any = adapter.connect(config)
    try:
        cursor: Any = adapter.execute(connection=connection, sql=sql)
        return tuple(tuple(row) for row in cursor.fetchall())
    finally:
        adapter.close(connection)


def assert_current_sqlserver_snapshot_rows_from_case(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_rows: tuple[tuple[object, ...], ...],
) -> None:
    assert_current_sqlserver_snapshot_rows(
        schema_name=schema_name,
        config=config,
        expected_rows=expected_rows,
    )


def assert_current_sqlserver_snapshot_rows(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_rows: tuple[tuple[object, ...], ...],
) -> None:
    rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, region_id, plan_name, "
            "CAST(effective_from AS DATE), CAST(effective_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='current_customer_snapshot')} "
            "ORDER BY customer_id, region_id, effective_from"
        ),
        config=config,
    )
    assert stringify_warehouse_rows(rows) == expected_rows


def assert_sqlserver_snapshot_matrix_rows(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_current_rows: tuple[tuple[object, ...], ...],
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...],
    expected_historical_check_rows: tuple[tuple[object, ...], ...],
) -> None:
    assert_current_sqlserver_snapshot_rows(
        schema_name=schema_name,
        config=config,
        expected_rows=expected_current_rows,
    )
    historical_timestamp_rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, plan_name, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_customer_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    historical_check_rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, status, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_membership_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    assert stringify_warehouse_rows(historical_timestamp_rows) == expected_historical_timestamp_rows
    assert stringify_warehouse_rows(historical_check_rows) == expected_historical_check_rows


def assert_sqlserver_snapshot_apply_rows(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_current_check_rows: tuple[tuple[object, ...], ...],
    expected_current_delete_rows: tuple[tuple[object, ...], ...],
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...],
    expected_historical_check_rows: tuple[tuple[object, ...], ...],
) -> None:
    current_check_rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, status, CASE WHEN valid_to IS NULL THEN 1 ELSE 0 END "
            f"FROM {relation_name(schema_name=schema_name, name='current_check_snapshot')} "
            "ORDER BY customer_id, status, CASE WHEN valid_to IS NULL THEN 1 ELSE 0 END"
        ),
        config=config,
    )
    current_delete_rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, plan_name, CASE WHEN valid_to IS NULL THEN 1 ELSE 0 END "
            f"FROM {relation_name(schema_name=schema_name, name='current_delete_snapshot')} "
            "ORDER BY customer_id, plan_name, CASE WHEN valid_to IS NULL THEN 1 ELSE 0 END"
        ),
        config=config,
    )
    historical_timestamp_rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, plan_name, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_timestamp_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    historical_check_rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT customer_id, status, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_check_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    assert stringify_warehouse_rows(current_check_rows) == expected_current_check_rows
    assert stringify_warehouse_rows(current_delete_rows) == expected_current_delete_rows
    assert stringify_warehouse_rows(historical_timestamp_rows) == expected_historical_timestamp_rows
    assert stringify_warehouse_rows(historical_check_rows) == expected_historical_check_rows


def prepare_sqlserver_waffle_shop(*, tmp_path: Path, config: dict[str, object]) -> tuple[Path, str]:
    schema_name: str = build_unique_schema_name(prefix="sqb_waffle")
    project_dir: Path = prepare_waffle_shop(tmp_path)

    (project_dir / "sql" / "functions" / "sql" / "customer_orders.sql").unlink(missing_ok=True)
    (project_dir / "sql" / "functions" / "python" / "is_completed_order_py.py").unlink(
        missing_ok=True
    )
    (project_dir / "tests" / "unit" / "test_customer_orders_table_fn.sql").unlink(missing_ok=True)
    (project_dir / "tests" / "unit" / "test_fact_orders.sql").unlink(missing_ok=True)
    (project_dir / "sql" / "models" / "marts" / "daily_order_partitioned.sql").unlink(
        missing_ok=True
    )
    (project_dir / "tests" / "unit" / "test_is_completed_order_udf.sql").unlink(missing_ok=True)

    macro_path: Path = project_dir / "sql" / "models" / "marts" / "_macros" / "python" / "time.py"
    _rewrite(
        macro_path,
        (
            '    if ctx.adapter_name == "bigquery":\n'
            '        return f"TIMESTAMP_TRUNC({expression}, {grain.upper()})"\n'
            "    return f\"DATE_TRUNC('{grain}', {expression})\"",
            '    if ctx.adapter_name == "bigquery":\n'
            '        return f"TIMESTAMP_TRUNC({expression}, {grain.upper()})"\n'
            '    if ctx.adapter_name == "sqlserver":\n'
            "        if grain == 'hour':\n"
            '            return f"DATEADD(hour, DATEDIFF(hour, 0, {expression}), 0)"\n'
            "        if grain == 'day':\n"
            '            return f"CAST(CAST({expression} AS DATE) AS DATETIME2)"\n'
            "    return f\"DATE_TRUNC('{grain}', {expression})\"",
        ),
    )
    is_completed_order_path: Path = (
        project_dir / "sql" / "functions" / "sql" / "is_completed_order.sql"
    )
    _rewrite(is_completed_order_path, ("STRING", "NVARCHAR"))
    _rewrite(is_completed_order_path, ("BOOLEAN", "BIT"))
    _rewrite(
        is_completed_order_path,
        (
            "order_status = 'completed'",
            "CAST(CASE WHEN order_status = 'completed' THEN 1 ELSE 0 END AS BIT)",
        ),
    )
    fact_orders_path: Path = project_dir / "sql" / "models" / "marts" / "fact_orders.sql"
    _rewrite(
        fact_orders_path,
        (
            '__udf("is_completed_order_py")(o.status) AS is_completed_order_py,',
            '__udf("is_completed_order")(o.status) AS is_completed_order_py,',
        ),
    )
    project_file_path: Path = project_dir / "sqlbuild_project.toml"
    project_file_path.write_text(
        build_sqlserver_project_toml(
            project_name="waffle_shop",
            schema_name=schema_name,
            config=config,
        )
        + (
            '\n[settings]\ndefault_audit_severity = "warn"\n\n'
            '[path_defaults.staging]\nmaterialized = "view"\n'
        ),
        encoding="utf-8",
    )
    lookups_path: Path = project_dir / "sql" / "seeds" / "lookups.yml"
    _rewrite(lookups_path, ("type: VARCHAR", "type: NVARCHAR(100)"))
    raw_sources_path: Path = project_dir / "sql" / "sources" / "raw.yml"
    adapt_sqlserver_text_file(raw_sources_path)
    _rewrite(
        raw_sources_path,
        (
            "      - name: ordered_at\n        type: DATETIME2",
            "      - name: ordered_at\n        type: DATETIME",
        ),
    )
    raw_sources_text: str = raw_sources_path.read_text(encoding="utf-8")
    raw_sources_path.write_text(
        raw_sources_text.replace("    managed: true\n", f"    schema: {schema_name}\n"),
        encoding="utf-8",
    )
    (project_dir / _WAFFLE_LOADERS_FILE).unlink()
    return project_dir, schema_name


def write_sqlserver_waffle_sources(*, schema_name: str, config: dict[str, object]) -> None:
    """Write the rows the waffle shop's loaders return, since loaders can't write to SQL Server."""

    data: dict[str, Any] = runpy.run_path(str(WAFFLE_SHOP_DIR / _WAFFLE_LOADERS_FILE))
    customers: str = ", ".join(
        f"({row['id']}, '{row['first_name']}', '{row['last_name']}', '{row['email']}', "
        f"'{row['created_at']}')"
        for row in data["CUSTOMERS"]
    )
    orders: str = ", ".join(
        f"({row[0]}, {row[1]}, {row[2]}, {row[3]}, '{row[4]}', '{row[5]}')"
        for row in data["ORDERS"]
    )
    customers_relation: str = relation_name(schema_name=schema_name, name="raw_customers")
    orders_relation: str = relation_name(schema_name=schema_name, name="raw_orders")
    execute_sqlserver_sql(
        sql=(
            f"CREATE TABLE {customers_relation} (id INT, first_name NVARCHAR(100), "
            "last_name NVARCHAR(100), email NVARCHAR(100), created_at DATETIME2); "
            f"INSERT INTO {customers_relation} VALUES {customers}; "
            f"CREATE TABLE {orders_relation} (id INT, customer_id INT, waffle_type_id INT, "
            "quantity INT, ordered_at DATETIME, status NVARCHAR(100)); "
            f"INSERT INTO {orders_relation} VALUES {orders}"
        ),
        config=config,
    )


def _rewrite(path: Path, replacement: tuple[str, str]) -> None:
    """Replace text in a copied fixture file, failing when the fixture no longer contains it."""

    old, new = replacement
    text: str = path.read_text(encoding="utf-8")
    assert old in text, f"{path} no longer contains {old!r}; update the SQL Server fixture"
    path.write_text(text.replace(old, new), encoding="utf-8")


def build_sqlserver_table_index_project_files(
    *,
    project_toml: str,
    schema_name: str,
    kinds: tuple[str, ...] = tuple(_TABLE_INDEX_MODEL_HEADERS),
    suffixes: tuple[str, ...] = tuple(_TABLE_INDEX_BLOCKS),
) -> dict[str, str]:
    """A model of each kind (table, merge, append, snapshot) per `sqlserver (index ...)` setting."""

    files: dict[str, str] = {
        "sqlbuild_project.toml": project_toml,
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Orders the test writes.\n"
            f"    schema: {schema_name}\n"
        ),
    }
    for suffix in suffixes:
        for kind in kinds:
            files[f"sql/models/{kind}_{suffix}.sql"] = (
                f"MODEL (description 'Orders as a {kind} with index {suffix}.',\n"
                f"  {_TABLE_INDEX_MODEL_HEADERS[kind]}{_TABLE_INDEX_BLOCKS[suffix]}\n);\n\n"
                'SELECT order_id, amount, updated_at FROM __source("raw_orders")\n'
            )
    return files


def fetch_sqlserver_table_indexes(
    *, schema_name: str, config: dict[str, object], name_like: str = "%"
) -> tuple[tuple[str, str], ...]:
    rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql="SELECT t.name, i.type_desc FROM sys.tables t "
        "JOIN sys.schemas s ON s.schema_id = t.schema_id "
        "JOIN sys.indexes i ON i.object_id = t.object_id AND i.index_id IN (0, 1) "
        f"WHERE s.name = '{schema_name}' AND t.name <> 'raw_orders' AND t.name LIKE '{name_like}' "
        "AND t.name NOT LIKE '[_]sqlbuild%' ORDER BY t.name",
        config=config,
    )
    return tuple((str(name), str(kind)) for name, kind in rows)


def fetch_sqlserver_model_rows(
    *, schema_name: str, names: tuple[str, ...], config: dict[str, object]
) -> tuple[tuple[str, int, str], ...]:
    """Each model's row count and amount total, the second as text so decimals compare exactly."""

    union: str = " UNION ALL ".join(
        f"SELECT '{name}' AS name, COUNT(*) AS row_count, CAST(SUM(amount) AS NVARCHAR(40)) "
        f"AS total FROM {relation_name(schema_name=schema_name, name=name)}"
        for name in names
    )
    rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=f"SELECT name, row_count, total FROM ({union}) AS counts ORDER BY name", config=config
    )
    return tuple((str(name), int(str(count)), str(total)) for name, count, total in rows)


def sqlserver_table_access(
    *, schema_name: str, name: str, config: dict[str, object]
) -> tuple[object, tuple[tuple[object, ...], ...]]:
    """A table's explicit owner or '', and its (state, permission, grantee, column) rows."""

    relation: str = f"[{schema_name}].[{name}]"
    owner: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT COALESCE(USER_NAME(principal_id), '') FROM sys.objects "
            f"WHERE object_id = OBJECT_ID(N'{relation}')"
        ),
        config=config,
    )
    grants: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
        sql=(
            "SELECT p.state_desc, p.permission_name, USER_NAME(p.grantee_principal_id), "
            "COALESCE(COL_NAME(p.major_id, NULLIF(p.minor_id, 0)), '') "
            "FROM sys.database_permissions AS p "
            f"WHERE p.class = 1 AND p.major_id = OBJECT_ID(N'{relation}') ORDER BY 1, 2, 3, 4"
        ),
        config=config,
    )
    return owner[0][0], grants


def sqlserver_rows_as_user(
    *, user: str, sql: str, config: dict[str, object]
) -> tuple[tuple[object, ...], ...]:
    """Run one query as a database user that holds only the permissions granted to it."""

    return fetch_sqlserver_rows(sql=f"EXECUTE AS USER = N'{user}'; {sql}; REVERT;", config=config)


def plan_schema_findings(*, plan_stdout: str) -> tuple[str, ...]:
    """The kinds of the schema findings `sqb plan --json` reports across its models."""

    kinds: list[str] = []
    model: dict[str, Any]
    for model in json.loads(plan_stdout)["models"]:
        finding: dict[str, Any]
        for finding in model.get("schema_findings") or ():
            kinds.append(finding["kind"])
    return tuple(kinds)
