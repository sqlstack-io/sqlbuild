<!-- generated-by: sqlbuild skills -->

# Loading Data

> Choose how data gets into your warehouse: a load, a Python loader, or a loader that writes its own table.

Online: https://sqlbuild.com/docs/concepts/loading-data/

## Contents

- A load: SQLLoad reads the source
- Files Snowflake reads in place
- A Python loader
- A loader that writes its own table
- Limitations

SQLBuild fills sources in three ways: a `load:` reads a system SQLLoad supports, a `@loader` returns
or yields rows from Python, and a self-managed loader writes its table with its own SQL. Pick the
first one that can read your data; each later route gives you more control and more to maintain.

| Your data | Route | Rows pass through SQLBuild's worker |
| --- | --- | --- |
| Files in S3 under a Snowflake external stage | [`load:`](#files-snowflake-reads-in-place) with the connection's `load_method` | No: Snowflake `COPY`s them from the stage |
| Files, a database table, Google Sheets, an HTTP API SQLLoad reads | [`load:`](#a-load-sqlload-reads-the-source) | Yes, in batches |
| An API or library only Python can call | [`@loader`](#a-python-loader) that yields batches | Yes, one batch at a time |
| Anything your warehouse loads with its own SQL | [Self-managed loader](#a-loader-that-writes-its-own-table) | No |

Every route writes through the target's [`loader_connection`](project-configuration.md#targets),
or its warehouse connection when it names none, and `sqb plan` shows what each load will do before
`sqb build` runs it.

## A load: SQLLoad reads the source

Declare a `load:` in a sources file with SQLLoad's source keys. SQLBuild runs it before the models
that read its tables:

```yaml
# sql/sources/shop.yml
load:
  name: shop
  kind: postgres
  connection: shop_db
  include: [public.orders]
  write_strategy: merge
  tables:
    public.orders:
      unique_key: id
sources:
  - name: shop__orders
    description: Orders from the shop database
```

SQLLoad reads the rows in batches, so memory stays flat however large the table is. See
[Loads](sources.md#loads) for how a load names its tables and when it runs, and
[SQLLoad's sources](https://sqlload.io/docs/sources/) for each kind's keys.

### Several loads in one file

List loads under `loads:` to keep related loads in one file, and put the settings they share under
`load_defaults:`. Each load is still its own node, selected, run and retried on its own:

```yaml
# sql/sources/shop.yml
load_defaults:
  kind: files
  connection: lake
  format: parquet
  write_strategy: append

loads:
  - name: orders
    path: shop/orders/
    table_name: shop__orders
  - name: customers
    path: shop/customers/
    table_name: shop__customers
  - name: support
    kind: postgres
    connection: support_db
    include: [public.tickets]
    write_strategy: replace
    format: null

sources:
  - name: shop__orders
  - name: shop__customers
  - name: support__tickets
```

A load's own key replaces the default whole, and `null` removes it, as `support` does with
`format`. Moving a load between files, or from `load:` to `loads:`, keeps its table and state: the
next build doesn't reload it.

Details:

- `load_defaults` applies only to the `loads:` of its own file. It can't set `name`, `table_name`,
  `tables` or `include`, which each load sets for itself, and a file with `load:` can't have one.
- A default that doesn't apply to a load's kind, and isn't set to `null`, fails compiling at the
  load's line, naming the load and the key.
- Every source in a `loads:` file must be filled by one of its loads. Keep a source that no load
  fills, such as a table another tool writes, in a sources file without loads.
- When several loads' names begin a source's name, the longest one fills it: `shop__eu__orders`
  belongs to `shop__eu`, not `shop`. Two loads giving the same literal table name fail.
- A file can't declare both `load:` and `loads:`, and load names are unique across the project.

### Per-target connection values

A target can change a source connection's values, such as reading a staging database in `dev`.
Each key under `[targets.<name>.connections.<connection>]` replaces that key, a table included,
when the target loads; local config's keys apply over the project's:

```toml
# sqlbuild_project.toml
[connections.shop_db]
kind = "postgres"
host = "shop.internal"
dbname = "shop"

[targets.dev.connections.shop_db]
host = "shop-staging.internal"
```

Naming a connection that isn't a source connection, or setting its `kind`, fails, and SQLLoad
checks each target's merged settings when the project compiles.

### Reading another target's tables

A target whose [`defer_sources_to`](python-nodes/loaders.md#source-deferral) names
another target reads the sources a load fills from that target, in the schema the load writes
there. Its loads still write to its own schema, and `sqb build --no-load` needs no credentials for
the load's connection.

## Files Snowflake reads in place

On Snowflake, files in S3 can load without passing through SQLBuild at all. Name an existing
external stage over the bucket in the Snowflake connection's `load_method`:

```toml
# sqlbuild_project.toml
[connections.warehouse]
account = "my_org-my_account"
user = "loader"
private_key_path = "~/.ssh/snowflake_loader.p8"
load_method = { type = "external_stage", url = "s3://orders-lake/", name = "RAW_DB.LANDING.ORDERS_LAKE" }

[connections.lake]
kind = "s3"
bucket = "orders-lake"
region = "eu-west-1"
```

```yaml
# sql/sources/lake.yml
load:
  name: lake
  kind: files
  connection: lake
  path: orders/
  format: parquet
  write_strategy: append
  table_name: lake__orders
sources:
  - name: lake__orders
    description: Orders exported to the lake
```

`sqb plan` checks the stage through the target's session and shows the route under the table:

```text
└── LAKE__ORDERS   append   12 new of 40 files
    └── route  Snowflake COPYs directly from s3://orders-lake/orders/ (nothing through the loader)
```

`sqb build` then runs Snowflake's `COPY INTO` from the stage and says so after the load's rows,
as `rows=40  in place`. A files load whose files pass through the loader, because SQLLoad reads
them or `copy_to_internal_stage` copies them to the stage, shows `through the loader` instead;
loads of other sources show no route. SQLBuild still lists the files to find new ones, and reads
them to work out their columns.

To keep every other table off the bucket, stage them in Snowflake's user stage and name the
external stage in `file_stage` instead:

```toml
load_method = { type = "internal_user_stage" }
file_stage = { name = "RAW_DB.LANDING.ORDERS_LAKE", url = "s3://orders-lake/", connection = "lake" }
```

Files under `file_stage`'s `url` load in place from it, and every other table, such as a Postgres
load or a `@loader`, uploads through `@~`. SQLLoad only lists and reads under the stage, so its
`connection` can be read-only. A `file_stage` beside an `external_stage` load method fails. Add
`in_place_only: true` to a `load:` to fail the plan, naming why, when one of its tables would not
load in place.

- The stage must exist, and the target's role must be able to see it. A missing or unusable stage
  fails the plan; the load never falls back to reading the files itself.
- Every `load:` and `@loader` on the connection stages through it, even one that reads no files,
  such as a Postgres load, and fails when it can't use it. SQLLoad writes their rows as Parquet
  under the stage's `url`, so the machine running the build needs write access to the bucket.
- To let SQLLoad create and manage the stage instead, give `load_method` a `storage_integration`
  in place of `name`. SQLLoad creates `_SQLLOAD_STAGE` in the loader schema with the target's role.
- S3 files Snowflake would read itself that no external stage covers, including files outside
  the stage's `url`, fail the plan. To load them anyway, add `copy_to_internal_stage = true` to the
  `load:`. SQLLoad then downloads the files unchanged and PUTs them to the user stage `@~`, which is
  much slower. Files SQLLoad has to read, such as xlsx, xml or ZIP files, or a table with checks or
  masked columns, still load through SQLLoad.
- Parquet lists, lists of lists and whole rows (`shape = "record"`) holding only text, integers,
  booleans, dates and floats load in place as `VARIANT`, 32-bit floats included. A float keeps its
  value, and NaN and infinities stay `NaN` and `Infinity`. A 32-bit float reads back as the double
  Snowflake widens it to, so `0.1` reads as `0.10000000149011612`. Structs, maps, decimals, times,
  timestamps and binary inside a list or a whole row fail the plan, naming the column. See
  [Files into Snowflake](https://sqlload.io/docs/targets/snowflake/#files-into-snowflake).
- A table with masked columns loads through SQLLoad, which has to see its rows; the plan says why.
  A `replace` with checks still loads in place: Snowflake copies the files into a build table, the
  checks run there, and the table is replaced only when they pass.
- On MotherDuck, `load_method` takes only `{ type = "local" }`. Warehouses other than Snowflake
  and MotherDuck have no `load_method`: SQLLoad picks each table's route itself, and a connection
  that sets one fails before anything runs.

See [SQLLoad's Snowflake target](https://sqlload.io/docs/targets/snowflake/) for the stage's
grants.

### Late-arriving files

A `delete_insert` files load with a partition `cursor_column`, such as a `day` folder, reads from
the newest day it holds. Set `lookback` to pick up days that arrive late: with `lookback: 2d`,
each run reads again from two days before the newest one and replaces those days whole, so a file
that lands a day late loads on the next run, and running again changes nothing. SQLBuild keeps no
record of which files it loaded.

A new file older than the lookback isn't loaded. `sqb plan` and the build warn of it by name, with
the `--start-cursor` that loads it; set `cursor_start` after it to leave it out.

The warning can't tell a late file from one whose rows the table deleted. When the table keeps 90
days but the folder keeps every file, each day the table drops warns on every run. Set
`cursor_start` to the oldest day the table keeps, and move it as the table drops days:

```yaml
load:
  name: events
  kind: files
  connection: lake
  path: events/
  format: parquet
  partition_columns: { day: date }
  cursor_column: day
  write_strategy: delete_insert
  lookback: 2d
  table_name: lake__events
  cursor_start: "2026-09-25"   # the oldest day the table keeps
```

## A Python loader

Write a `@loader` when only Python can read the data. Yield batches so memory stays flat; a loader
that returns one list holds every row in memory before SQLLoad writes any:

```python
@loader(write_strategy="append", cursor_column="updated_at")
def raw_orders(ctx):
    """Orders from the order API, a page at a time."""
    for page in fetch_order_pages(since=ctx.cursor_value):
        yield page
```

See [Loaders](python-nodes/loaders.md) for write strategies, saved state and
`ctx.http()`, which pages an HTTP API through SQLLoad without any Python paging code. A loader is one of
the [Python nodes](python-nodes/overview.md), which run in the same build as your SQL.

## A loader that writes its own table

A [self-managed loader](python-nodes/loaders.md#self-managed-loaders) returns `None`
and runs its own SQL, such as Snowflake's `COPY INTO` from a stage SQLBuild doesn't know about:

```python
@loader
def raw_payments(ctx):
    """Payments exported to the finance stage."""
    ctx.execute_sql(
        f"COPY INTO {ctx.destination} FROM @RAW_DB.LANDING.PAYMENTS "
        "FILE_FORMAT = (TYPE = PARQUET) MATCH_BY_COLUMN_NAME = CASE_INSENSITIVE"
    )
```

You own the table's shape, which files it has loaded and how it recovers from a failed run.
SQLLoad's write strategies, cursors and state aren't available.

## Limitations

- A load writes to DuckDB, MotherDuck, Postgres, Snowflake, Databricks, BigQuery and ClickHouse;
  see [Loads](sources.md#loads).
- A load takes the route SQLLoad's own connection to the same warehouse would, in place where the
  warehouse can read the files; `sqb plan` shows each table's route and why.
- SQLBuild leaves SQLLoad's target keys `json_type`, `staging_dir` and `keep_existing_tables`
  unset: DuckDB and MotherDuck `json` columns load as `JSON` text, a commit's rows wait in the
  system's temporary folder, and a load writes into an existing table as SQLLoad does by default.
