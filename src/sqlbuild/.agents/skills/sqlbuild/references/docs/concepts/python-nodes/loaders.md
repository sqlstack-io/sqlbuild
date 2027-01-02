<!-- generated-by: sqlbuild skills -->

# Loaders

> Load external data into source tables with Python functions.

Online: https://sqlbuild.com/docs/concepts/python-nodes/loaders/

## Contents

- Defining and binding a loader
- Column types and naming
- Schema changes
- Write strategies
- Loading from an HTTP API
- Self-managed loaders
- Loader context
- Loader dependencies
- Decorator parameters
- Auto-load and source deferral
- Loader and transformer roles
- Limitations

Loaders are `@loader` Python functions under `python/nodes/` that load external data into managed
source tables using [SQLLoad](https://github.com/sqlstack-io/sqlload)'s engine during `sqb build`
or `sqb load`. Loaders are the only [Python node](overview.md) kind that
writes into a SQL source.

## Defining and binding a loader

1. Write a `@loader` function in `python/nodes/<domain>/<name>/loader.py` (or a loader-only
   `@factory` in `loaders.py`; other declaration filenames fail with `D011`).
2. Declare a source with `managed: true` and the **same name** in `sql/sources/*.yml`.

```python
# python/nodes/loaders/raw_customers/loader.py
from sqlbuild.loaders import loader

@loader(write_strategy="replace")
def raw_customers(ctx):
    """Load customers from the CRM export."""
    return [
        {"id": 1, "name": "Leslie Knope", "email": "leslie@pawnee.gov"},
        {"id": 2, "name": "Ron Swanson", "email": "ron@pawnee.gov"},
    ]
```

```yaml
# sql/sources/raw.yml
sources:
  - name: raw_customers
    description: Customers
    managed: true
    columns:
      - name: id
        type: BIGINT
      - name: name
        type: VARCHAR
      - name: email
        type: VARCHAR
```

Yield batches instead of returning one big list to keep memory flat:

```python
@loader(write_strategy="append")
def raw_orders(ctx):
    """Orders, a page at a time."""
    for page in fetch_order_pages():
        yield page
```

| Return or yield | Loads |
| --- | --- |
| List of dicts | One row per dict |
| Single dict, Arrow (`pyarrow` / `polars` / `pandas`), `sl.json(...)` / `sl.ndjson(...)` (yield only) | Rows from each yielded object |
| [HTTP job](#loading-from-an-http-api) (`ctx.http().paginate(...)`) | Every page fetched by SQLLoad |
| `sl.checkpoint(...)` (yield only) | Commits rows loaded so far |
| `None` | Nothing — [self-managed loader](#self-managed-loaders) writes its own table |

The managed source YAML declares `columns` and `on_schema_change`; `@loader` declares write
options (`write_strategy`, `cursor_column`, `unique_key`, etc.). Models read managed sources with
`__source("raw_customers")` like any other source.

## Column types and naming

Declared source column types are cast during loading and validated at compile time against the
type SQLLoad creates for the active adapter. A logical array such as `array(float)` is created as
the adapter's own array type (`ARRAY` on Snowflake, `DOUBLE[]` on DuckDB, `ARRAY<FLOAT64>` on
BigQuery), and models read the column as that type. On Snowflake each `array(float)` element is a
`DOUBLE`, as in a list Snowflake loads in place, so `TYPEOF(scores[0])` is `DOUBLE` even for `1.0`,
and `-0.0` keeps its sign. Undeclared columns are inferred from Python values
(`bool` -> `BOOLEAN`, `int` -> `BIGINT`, `float` -> `DOUBLE`, `Decimal` -> `DECIMAL`, `str` ->
`VARCHAR`, `bytes` -> `BLOB`, `date` -> `DATE`, `datetime` -> `TIMESTAMP` / `TIMESTAMP WITH TIME ZONE`,
`dict`/`list` -> `JSON`; other types load as text). SQLLoad also adds `_sqlload_load_id` and
`_sqlload_loaded_at`.

NaN and infinities load as themselves in a `float` column or an `array(float)` list. In a column
declared as a decimal or an integer, or inside a nested value that loads as `JSON`, they fail the
load and name the column; on Snowflake, `VARIANT`, `ARRAY` and `OBJECT` keep them. Declare a list
column `array(float)` to keep them, or pass `on_nonfinite="null"` on `@loader` to load them as
`NULL`; Arrow float columns and `array(float)` lists keep them either way. See SQLLoad's
[NaN and infinities](https://sqlload.io/docs/sources/python/#nan-and-infinities).

By default, SQLLoad normalizes table and column names to `snake_case` (`OrderID` -> `order_id`).
Pass `naming="source"` on `@loader` to preserve exact source casing (intermediate loaders default
to `"source"`).

A table that already exists keeps its own names: rows land in its columns as stored, such as
`ORDER_TOTALS."X_RETURN_RATE:MEAN"`, and only new columns take `naming`. See
[Loading into an existing table](../sources.md#loads) for how each warehouse matches
names and how to declare such columns.

## Schema changes

Set `on_schema_change` on the managed source YAML (or on `@loader` for an
[intermediate loader](#intermediate-loaders)):

| `on_schema_change` | New column in rows | Declared column missing from rows |
| --- | --- | --- |
| `append_new_columns` (default) | Added to table | Loaded as `NULL` with warning |
| `ignore` | Dropped | Loaded as `NULL` with warning |
| `fail` | Fails load | Fails load |

Type changes on an existing column always fail the load. `contract: enforced` validates downstream
SQL usage and does not alter loader behavior.

## Write strategies

`@loader` passes SQLLoad table options directly (validated at compile time):

| Strategy | Required options | Behavior |
| --- | --- | --- |
| `replace` | — (no `cursor_column`) | Full table replacement on each run |
| `append` | — | Insert all returned rows without deduplication |
| `delete_insert` | `cursor_column` | Delete rows in `[ctx.cursor_value, ctx.cursor_end)`, then insert returned rows (rows outside the window fail the load) |
| `merge` | `unique_key` | Upsert by `unique_key` (optional `cursor_column` for incremental fetch) |

```python
@loader(write_strategy="delete_insert", cursor_column="event_at")
def raw_order_events(ctx):
    """Order events."""
    if ctx.cursor_value is None:
        return fetch_all_events()
    return fetch_events_since(ctx.cursor_value)
```

```python
@loader(write_strategy="merge", unique_key="customer_id", cursor_column="updated_at")
def raw_customers(ctx):
    """Customers."""
    return fetch_customers_since(ctx.cursor_value)
```

### Saved state

For cursorless APIs (such as sync tokens), pass `state="logged"` and read/assign any JSON value on
`ctx.state` — SQLLoad commits it atomically with the rows:

```python
@loader(write_strategy="append", state="logged")
def raw_payments(ctx):
    """Payments since the last sync."""
    page = fetch_payments(sync_token=ctx.state)
    yield page.rows
    ctx.state = page.next_sync_token
```

### Loading a chosen window

Pass `--start-cursor` and `--end-cursor` to [`sqb load`](../../cli/load.md) or `sqb build` to
override the automatic target maximum. The window includes its start. An end written as a date
includes that whole day, and an integer end includes that value, as in an
[incremental model](../incremental.md#explicit-cursor-windows); an end written with a time
stops just before it:

```bash
# 1 to 7 May, both days included
sqb load --select raw_daily_sales --start-cursor 2026-05-01 --end-cursor 2026-05-07
```

Bounds arrive on `ctx.cursor_value` and `ctx.cursor_end` typed to match the source's declared
cursor column (`DATE` -> `datetime.date`, timestamp -> `datetime.datetime`, integer -> `int`).
`ctx.cursor_end` is not included: for a date end it is the next day, and for an integer end one
more than it, so a decimal cursor loads every value below that next integer. An end before the
start, or a time end equal to it, fails with `P001` before anything runs; an integer end equal to
the start loads that value. Text cursor columns are rejected.

| Loader without `cursor_column` | `sqb load` | `sqb build` |
|--------------------------------|------------|-------------|
| With `--start-cursor`/`--end-cursor` | Fails before loading, naming the loader | Loads everything with its `write_strategy`, shown as `unbounded` in the plan; the window still bounds models and loaders that have a cursor. Fails with `P001` when no selected node has a cursor |

## Loading from an HTTP API

Bind an `http` [source connection](../project-configuration.md#warehouse-and-source-connections)
with `connection=` and return `ctx.http()` jobs so SQLLoad handles pagination, auth, rate limits,
and retries:

```toml
# sqlbuild_project.toml
[connections.shop]
kind = "http"
base_url = "https://shop.example.com/api"
auth = { kind = "bearer" }
token = "${env:SHOP_TOKEN}"
rate_limit = "10/s"
```

```python
import sqlload_api as sl
from sqlbuild.loaders import loader

@loader(connection="shop", write_strategy="merge", unique_key="order_id")
def raw_orders(ctx):
    """Orders from the shop API."""
    return ctx.http().paginate("/orders", paginator=sl.next_link("$.next"), select="$.items")
```

## Self-managed loaders

Omit `write_strategy` and return `None` to write the destination table yourself (for example with
`COPY INTO` or an external tool):

```python
@loader
def raw_status(ctx):
    """Load the order status lookup."""
    ctx.execute_sql(f"DROP TABLE IF EXISTS {ctx.destination}")
    ctx.execute_sql(
        f"CREATE TABLE {ctx.destination} AS "
        "SELECT 1 AS status_id, 'loaded' AS status_name"
    )
```

Self-managed loaders still receive `ctx.cursor_value` / `ctx.cursor_end` when `cursor_column` is
set, but do not use SQLLoad (`state`, `ctx.http()`, `cursor_start`, `lookback`, `timezone` are
unavailable). Loaders with a `write_strategy` must return `[]` rather than `None` to load zero
rows. Return `ctx.skip(reason=...)` to skip loading without touching existing data.

## Loader context

Annotate `ctx: LoaderContext` (required by `SQBRPYTHON007`). Note that `ctx.connection` is the
connection the loader writes its destination through (the target's `loader_connection` when it
sets one); SQLLoad's source connection is `ctx.source_connection`.

| Property / Method | Description |
| --- | --- |
| `table`, `cursor_column`, `cursor_value`, `cursor_end`, `state`, `is_reload` | SQLLoad table, cursor window, saved state, and `--reload` flag |
| `source_connection`, `http(headers=...)` | Bound source connection settings and HTTP job builder |
| `destination`, `destination_database`, `destination_schema`, `destination_name` | Destination relation identifiers |
| `run_id`, `target`, `target_config`, `vars`, `adapter`, `connection` | Run metadata, [Target settings](overview.md#target-settings), and warehouse handle |
| `execute_sql(sql)`, `query(sql)`, `qualify_name(name)` | Run SQL and qualify relation names |
| `log.info(...)`, `.warning(...)`, `.error(...)` | Structured milestone logs |
| `skip(reason, mode="soft" \| "hard")`, `result(...)` | Skip or return a self-managed result |
| `result_of(fn)`, `results_of(fn, limit=N)` | Read persisted results of upstream assets or loaders |
| `loader(fn)`, `source(name)` | Return a `LoaderRelationRef` (`.destination`, `.current_cursor_value`, `.max(col)`) |

## Loader dependencies

Declare upstream loaders or assets with `depends_on`:

```python
@loader(depends_on=[raw_accounts])
def raw_account_metrics(ctx):
    """Account metrics."""
    accounts = ctx.loader(raw_accounts)
    rows = ctx.query(f"SELECT account_id FROM {accounts.destination}").fetchall()
    return [{"account_id": row[0], "metric": "active"} for row in rows]
```

- Read upstream loaders via `ctx.loader(...)` and sources via `ctx.source(...)` (hard-coding
  project table names fails with `P008`; see
  [Hard-coded relation names](sql-references.md#hard-coded-relation-names)).
- Read upstream assets via `ctx.result_of(...)`. If an upstream asset fails or hard-skips, the
  loader and downstream models skip. If all upstream assets soft-skip, only the load skips: the
  source keeps its existing data and the models reading it run on that table, or skip with
  `upstream <source> was not run` when the table doesn't exist yet. The same holds for a loader
  that calls `ctx.skip(...)` itself.
- Depending on an asset that reads SQL is a
  [warehouse round trip](overview.md#warehouse-round-trips) and requires
  `allow_warehouse_round_trips = true`.

### Intermediate loaders

Loaders referenced via `depends_on` with no matching managed source write to `__loader__<name>`
(override with `destination="..."`) and declare `columns` and `on_schema_change` on `@loader`.
When the target uses `schema = "preserve"`, intermediate loaders must include a schema in
`destination` (`S103` otherwise).

## Decorator parameters

| Parameter | Description |
| --- | --- |
| `depends_on` | Upstream loaders, assets, or [`job()`/`tag()`](sql-references.md#depending-on-a-job-or-a-tag) sets |
| `connection` | Bound [source connection](../project-configuration.md#warehouse-and-source-connections) (not a warehouse connection) |
| `destination`, `columns` | Intermediate loaders only (managed sources declare these in YAML) |
| `description` | Required unless set on the managed source YAML (defaults to docstring) |
| SQLLoad options | `write_strategy`, `cursor_column`, `unique_key`, `state`, `naming`, etc. |

## Auto-load and source deferral

`sqb build` runs managed loaders automatically when `auto_load_sources = true` (default). Override
per run with `--load`, `--no-load` (keeps selected managed sources in the plan for audits without
loading), or `--reload` (`ctx.is_reload = True`).

### Source deferral

`loader_schema` controls where a target's loads and loaders write; `defer_sources_to` optionally
redirects `__source()` and Python `source()` reads of the sources they fill to another target,
without changing where they write:

```toml
[targets.dev]
schema = "analytics_dev"
loader_schema = "raw_dev"
defer_sources_to = "prod"

[targets.prod]
schema = "analytics_prod"
loader_schema = "raw_prod"
```

With this config, `sqb load --target dev` writes to `raw_dev`, while dev models read `raw_prod`.
Cursor bounds and freshness checks read the same table as the models.

- A source a [load](../sources.md#loads) fills reads the schema the load writes into on
  the other target: the load's own `destination_schema`, then that target's `loader_schema`, then
  its `schema`.
- Finding that table never lists the load's files or needs its connection's credentials, so
  `sqb build --no-load` works without them.
- Two targets on the same database cannot share a managed-loader write schema.

## Loader and transformer roles

A target's `loader_connection` names the warehouse connection every load and loader writes its
destination through: SQLLoad's rows and its own bookkeeping, the SQL a self-managed loader runs,
and each loader's result and fingerprint in `loader_schema`. Models, tests, audits, snapshots,
assets, checks and SQLBuild's own tables stay on `connection` and out of `loader_schema`, so the
loader role owns that schema alone, and [`sqb janitor`](../../cli/janitor.md#loader-schema) leaves
it alone by default. In a raw schema that already
exists, the loader role needs `USAGE` and `CREATE` on that schema, not on the database. Without
`loader_connection`, loads use `connection` as before.

```toml
[connections.transformer]
host = "db.internal"
user = "transformer"

[connections.loader]
host = "db.internal"
user = "loader"

[targets.prod]
connection = "transformer"
loader_connection = "loader"
schema = "analytics"
loader_schema = "raw"
```

The loader connection resolves like `connection`: project and local settings for its name, secret
expansion and the target's warehouse rules, but never the writer's credentials. Its statements carry
the same query tags, are recorded and costed with the run, and are cancelled with it. When the
warehouse refuses a load for privileges, the error names the role, the table and the statement.
`sqb plan` and `sqb build` plan loads through `connection`, which only reads, so that role needs
to read the raw tables but not write them. DuckDB and MotherDuck reject `loader_connection`: they
load through the build's own database connection.

### Checked before the run

`sqb plan` and `sqb build` check, before any node runs, that the load identity (`loader_connection`,
or `connection` without it) can write what each planned SQLLoad load and loader needs: create a new
table in its schema, and on an existing table `INSERT`, plus `DELETE` for `delete_insert`,
`UPDATE` for `merge`, and for `replace` ownership on Snowflake or `DELETE` on PostgreSQL, which
keeps the table and rewrites its rows. A load the identity definitely can't write fails with `N011`
before it starts, naming the role, the table and the missing privilege; its downstream is blocked
and other nodes run. `sqb plan` lists the refusal with its warnings, in text and `--json`.

| Warehouse | What decides |
| --- | --- |
| PostgreSQL | One catalog query for every destination. |
| Snowflake | The database's information schema, read once. A table without the `_SQLLOAD_LOAD_ID` column also needs ownership, since SQLLoad adds it. |
| BigQuery, ClickHouse, DuckDB, MotherDuck | Not checked; the warehouse's own error names what is missing. |

When the catalog can't decide or can't be read, the load goes ahead. On Snowflake that is the case with secondary
roles in use, a schema the role can't see, or a grant to a database role that could cover what is
missing.

## Limitations

Loaders are supported on DuckDB, MotherDuck, PostgreSQL, Snowflake, BigQuery, and ClickHouse.
SQLite, SQL Server, custom adapters, and Databricks are not supported.
